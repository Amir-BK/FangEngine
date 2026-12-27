// olditems - what lies about, as it looks after years in a cupboard or in the rain (docs/design/bleak.md): tins with half their label, a scuffed
// bottle, a chipped first-aid box, open cartons of cartridges, a stale loaf, boards with their nails, rags, a flask in its worn cover. Only the
// picture: how much room a thing takes, which the loot's rules go by on the client and the server (survive_loot.rs, item_meshes), is that of the
// shape it had before, and a shape here stays inside that (world/itemview looks at every one).
// The arms and what is fitted to a gun are in oldarms.rs.
// Clothes, hats and packs are not here: they have the colours that the figure wears them in (worldvk's invpics.rs), and go with the figures' look.

use fang::batch::{Batch, MAT_ENAMEL, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use survival::item::{self, ItemId, Kind};

use crate::oldarms;
use crate::shapes::{link, quad_pts, tri_pts, Local};

const TIN: Color = Color { r: 148, g: 146, b: 138 };
const RUST: Color = Color { r: 126, g: 92, b: 70 };
const PAPER: Color = Color { r: 196, g: 188, b: 166 };
const DARK: Color = Color { r: 58, g: 57, b: 54 };

// A colour as it is after years: greyer, and nearer to that of dust.
pub fn aged(c: Color) -> Color {
    let grey = ((c.r as u32 * 77 + c.g as u32 * 150 + c.b as u32 * 29) >> 8) as u8;
    c.mix(Color::rgb(grey, grey, grey), 0.24).mix(Color::rgb(142, 132, 112), 0.20)
}

// Whether the old shape of a thing may be aged by its colours alone: not what is worn (see above), nor what is held as it lies there.
pub fn ages(id: ItemId) -> bool {
    let k = item::def(id).kind;
    k != Kind::Gear && k != Kind::Weapon
}

// The new shape of a thing, `f` its place; false: it has none yet.
pub fn draw(b: &mut Batch, x: f64, y: f64, z: f64, turn: f32, id: ItemId) -> bool {
    let f = Local::new(x, y, z, turn);
    match id {
        item::BEANS => tin(b, &f, Color::rgb(170, 132, 78), Color::rgb(112, 118, 84), 2),
        item::SOUP => tin(b, &f, Color::rgb(150, 82, 66), PAPER, 5),
        item::SODA => can(b, &f),
        item::PEANUT_BUTTER => jar(b, &f),
        item::WATER => bottle(b, &f, true),
        item::EMPTY_BOTTLE => bottle(b, &f, false),
        item::BANDAGE => dressing(b, &f),
        item::MEDKIT => first_aid(b, &f),
        item::MRE => pouch(b, &f, 1.0, Color::rgb(134, 122, 92), Color::rgb(86, 80, 66)),
        item::CHIPS => pouch(b, &f, 1.0, Color::rgb(176, 146, 84), Color::rgb(140, 72, 56)),
        item::RATION_BAR => pouch(b, &f, 0.42, Color::rgb(168, 158, 124), Color::rgb(108, 112, 88)),
        item::CHOCOLATE => pouch(b, &f, 0.36, Color::rgb(120, 92, 74), Color::rgb(176, 160, 130)),
        item::CRACKERS => carton(b, &f, Color::rgb(168, 146, 104), Color::rgb(112, 88, 66)),
        item::CEREAL => carton(b, &f, Color::rgb(104, 122, 142), Color::rgb(180, 158, 104)),
        item::AMMO_9 => rounds(b, &f, Color::rgb(142, 126, 98), Color::rgb(168, 124, 84), true),
        item::AMMO_44 => rounds(b, &f, Color::rgb(112, 108, 116), Color::rgb(158, 150, 140), true),
        item::AMMO_308 => rounds(b, &f, Color::rgb(104, 114, 92), Color::rgb(164, 118, 80), true),
        item::AMMO_556 => rounds(b, &f, Color::rgb(116, 118, 96), Color::rgb(104, 122, 92), true),
        item::AMMO_762 => rounds(b, &f, Color::rgb(140, 108, 80), Color::rgb(150, 104, 76), true),
        item::SHELLS => rounds(b, &f, Color::rgb(142, 86, 70), Color::rgb(150, 74, 62), false),
        item::NAILS => nails(b, &f),
        item::SCRAP => scrap(b, &f),
        item::APPLE => apple(b, &f),
        item::PEAR => pear(b, &f),
        item::BREAD => loaf(b, &f),
        item::CHEESE => cheese(b, &f),
        item::JAM => preserve(b, &f),
        item::BERRIES => berries(b, &f),
        item::MUSHROOMS => mushrooms(b, &f),
        item::JAM_BREAD => slice(b, &f, true),
        item::CHEESE_BREAD => slice(b, &f, false),
        item::WOOD => planks(b, &f),
        item::CLOTH => rags(b, &f),
        item::TWINE => twine(b, &f),
        item::TAPE => tape(b, &f),
        item::BATTERIES => cells(b, &f),
        item::SOAP => soap(b, &f),
        item::BOLTS => bolts(b, &f),
        item::FIRE_BOTTLE => fire_bottle(b, &f),
        item::CANTEEN => canteen(b, &f, 6.8),
        item::HALF_CANTEEN => canteen(b, &f, 3.9),
        item::EMPTY_CANTEEN => canteen(b, &f, 0.0),
        _ => return oldarms::draw(b, &f, id),
    }
    b.mat = MAT_PLAIN;
    true
}

// ---- round things ---------------------------------------------------------------------------------------------------------

// A band of a round thing: from ring to ring, each a radius and a height; its colour and material.
pub type Band = ([f32; 2], [f32; 2], Color, u8);

const SIDES: usize = 8;

fn rim(f: &Local, r: f32, h: f32, k: usize) -> Vec3 {
    let a = (k % SIDES) as f32 * (6.2831855 / SIDES as f32);
    f.at(r * cos(a), h, r * sin(a))
}

// The bands round the upright through `f`; those from side `first` on, `count` of them, are of `other` in band `torn`.
pub fn turned(b: &mut Batch, f: &Local, bands: &[Band], torn: usize, first: usize, count: usize, other: Color) {
    for n in 0..bands.len() {
        let (lo, hi, col, mat) = bands[n];
        b.mat = mat;
        for k in 0..SIDES {
            let off = n == torn && (k + SIDES - first) % SIDES < count;
            let c = if off { other } else { col };
            // away from the middle, or up when the band is level, or in when it goes down
            let mid = if hi[1] < lo[1] { rim(f, 9.0, (lo[1] + hi[1]) * 0.5, k) } else { f.at(0.0, (lo[1] + hi[1]) * 0.5 - 0.4, 0.0) };
            quad_pts(b, rim(f, lo[0], lo[1], k), rim(f, lo[0], lo[1], k + 1), rim(f, hi[0], hi[1], k + 1), rim(f, hi[0], hi[1], k), mid, c);
        }
    }
}

pub fn lid(b: &mut Batch, f: &Local, r: f32, h: f32, col: Color, mat: u8) {
    b.mat = mat;
    for k in 0..SIDES {
        tri_pts(b, f.at(0.0, h, 0.0), rim(f, r, h, k), rim(f, r, h, k + 1), f.at(0.0, h - 2.0, 0.0), col);
    }
}

// A tin: bare where the label has come off, and rusty there.
fn tin(b: &mut Batch, f: &Local, label: Color, band: Color, torn: usize) {
    turned(b, f, &[
        ([3.28, 0.0], [3.28, 1.1], TIN, MAT_ENAMEL),
        ([3.34, 1.1], [3.34, 4.7], label, MAT_PLAIN),
        ([3.34, 4.7], [3.34, 6.6], band, MAT_PLAIN),
        ([3.28, 6.6], [3.5, 7.4], TIN.scaled(0.9), MAT_ENAMEL),
        ([3.5, 7.4], [3.5, 8.0], TIN, MAT_ENAMEL),
        ([3.5, 8.0], [3.0, 8.0], TIN.scaled(1.1), MAT_ENAMEL),
        ([3.0, 8.0], [3.0, 7.5], TIN.scaled(0.7), MAT_PLAIN),
    ], 1, torn, 2, RUST);
    lid(b, f, 3.0, 7.5, TIN.scaled(0.94), MAT_ENAMEL);
}

// A drinks can, narrower at both ends.
fn can(b: &mut Batch, f: &Local) {
    let red = Color::rgb(152, 74, 64);
    turned(b, f, &[
        ([2.6, 0.0], [3.2, 0.7], TIN, MAT_ENAMEL),
        ([3.2, 0.7], [3.2, 3.0], red, MAT_ENAMEL),
        ([3.2, 3.0], [3.2, 4.2], PAPER, MAT_ENAMEL),
        ([3.2, 4.2], [3.2, 6.9], red, MAT_ENAMEL),
        ([3.2, 6.9], [2.7, 7.8], TIN, MAT_ENAMEL),
        ([2.7, 7.8], [2.4, 7.8], TIN.scaled(1.1), MAT_ENAMEL),
        ([2.4, 7.8], [2.4, 7.5], TIN.scaled(0.7), MAT_PLAIN),
    ], 3, 6, 1, TIN);
    lid(b, f, 2.4, 7.5, TIN.scaled(0.9), MAT_ENAMEL);
}

// A jar with a screwed lid.
fn jar(b: &mut Batch, f: &Local) {
    let glass = Color::rgb(138, 104, 72);
    turned(b, f, &[
        ([3.0, 0.0], [3.35, 0.5], glass, MAT_ENAMEL),
        ([3.35, 0.5], [3.35, 1.5], glass, MAT_ENAMEL),
        ([3.4, 1.5], [3.4, 4.9], PAPER, MAT_PLAIN),
        ([3.35, 4.9], [3.0, 6.0], glass, MAT_ENAMEL),
        ([3.2, 6.0], [3.2, 7.8], Color::rgb(150, 92, 70), MAT_ENAMEL),
    ], 2, 1, 1, glass);
    lid(b, f, 3.2, 7.8, Color::rgb(158, 100, 76), MAT_ENAMEL);
}

// A plastic bottle, scuffed, with its label; an empty one has its cap beside it.
fn bottle(b: &mut Batch, f: &Local, full: bool) {
    let clear = Color::rgb(168, 184, 186);
    let wet = if full { Color::rgb(122, 150, 160) } else { clear };
    turned(b, f, &[
        ([2.4, 0.0], [2.9, 0.6], wet, MAT_ENAMEL),
        ([2.9, 0.6], [2.9, 2.6], wet, MAT_ENAMEL),
        ([2.9, 2.6], [2.6, 3.0], wet.scaled(0.9), MAT_ENAMEL),
        ([2.6, 3.0], [2.9, 3.4], wet.scaled(1.06), MAT_ENAMEL),
        ([2.95, 3.4], [2.95, 6.4], Color::rgb(112, 128, 140), MAT_PLAIN),
        ([2.9, 6.4], [2.9, 7.4], wet, MAT_ENAMEL),
        ([2.9, 7.4], [1.2, 10.0], clear, MAT_ENAMEL),
        ([1.2, 10.0], [1.2, 11.2], clear.scaled(1.05), MAT_ENAMEL),
    ], 4, 3, 2, wet);
    let (blue, foot) = (Color::rgb(84, 102, 122), if full { 11.2 } else { 0.0 });
    let g = if full { *f } else { Local { origin: f.at(4.6, 0.0, 0.0), front: f.front, up: f.up, side: f.side } };
    turned(b, &g, &[([1.55, foot], [1.55, foot + 1.2], blue, MAT_ENAMEL)], 9, 0, 0, blue);
    lid(b, &g, 1.55, foot + 1.2, blue.scaled(1.1), MAT_ENAMEL);
    if !full {
        lid(b, f, 1.2, 11.2, clear.scaled(0.6), MAT_PLAIN);
    }
}

// A field dressing: a roll of gauze in a printed wrapper, its end come loose.
fn dressing(b: &mut Batch, f: &Local) {
    let gauze = Color::rgb(190, 183, 163);
    turned(b, f, &[
        ([3.2, 0.0], [3.2, 0.9], gauze, MAT_PLAIN),
        ([3.28, 0.9], [3.28, 3.0], Color::rgb(150, 144, 118), MAT_PLAIN),
        ([3.2, 3.0], [3.2, 4.0], gauze, MAT_PLAIN),
        ([3.2, 4.0], [2.1, 4.0], gauze.scaled(1.04), MAT_PLAIN),
        ([2.1, 4.0], [1.0, 4.0], gauze.scaled(0.86), MAT_PLAIN),
    ], 1, 3, 1, gauze);
    lid(b, f, 1.0, 3.7, gauze.scaled(0.55), MAT_PLAIN);
    let (p, q) = (f.at(2.2, 0.0, 2.3), f.at(3.55, 0.0, 0.4));
    let (up, away) = (f.up * 0.04, f.at(3.6, 1.0, 3.6));
    for behind in [away, f.at(0.0, 1.0, 0.0)] {
        quad_pts(b, p, q, q + up, p + up, behind, gauze.scaled(0.95));
    }
    // the cross on the wrapper
    let red = Color::rgb(140, 70, 60);
    for (w, h0, h1) in [(0.95, 1.65, 2.25), (0.32, 1.2, 2.7)] {
        quad_pts(b, f.at(-w, h0, -3.22), f.at(w, h0, -3.22), f.at(w, h1, -3.22), f.at(-w, h1, -3.22), f.at(0.0, 2.0, 0.0), red);
    }
}

// ---- boxes ----------------------------------------------------------------------------------------------------------------

// The four sides of a box from height `h0` to `h1`, half as long and wide as `lo` says at its foot and `hi` at its head.
pub fn sides(b: &mut Batch, f: &Local, lo: [f32; 2], hi: [f32; 2], h0: f32, h1: f32, col: Color) {
    let mid = f.at(0.0, (h0 + h1) * 0.5, 0.0);
    for (s, t) in [((-1.0, -1.0), (1.0, -1.0)), ((1.0, -1.0), (1.0, 1.0)), ((1.0, 1.0), (-1.0, 1.0)), ((-1.0, 1.0), (-1.0, -1.0))] {
        quad_pts(b, f.at(s.0 * lo[0], h0, s.1 * lo[1]), f.at(t.0 * lo[0], h0, t.1 * lo[1]), f.at(t.0 * hi[0], h1, t.1 * hi[1]), f.at(s.0 * hi[0], h1, s.1 * hi[1]), mid, col);
    }
}

// A level piece at height `h`, from a0 to a1 and d0 to d1.
pub fn level(b: &mut Batch, f: &Local, a0: f32, a1: f32, d0: f32, d1: f32, h: f32, col: Color) {
    quad_pts(b, f.at(a0, h, d0), f.at(a1, h, d0), f.at(a1, h, d1), f.at(a0, h, d1), f.at(a0, h - 1.0, d0), col);
}

// A small block, without a bottom.
pub fn block(b: &mut Batch, f: &Local, a: [f32; 2], d: [f32; 2], h: [f32; 2], col: Color) {
    let mid = f.at((a[0] + a[1]) * 0.5, (h[0] + h[1]) * 0.5, (d[0] + d[1]) * 0.5);
    let g = Local { origin: mid, front: f.front, up: f.up, side: f.side };
    let (x, y, z) = ((a[1] - a[0]) * 0.5, (h[1] - h[0]) * 0.5, (d[1] - d[0]) * 0.5);
    sides(b, &g, [x, z], [x, z], -y, y, col);
    level(b, &g, -x, x, -z, z, y, col);
}

// A first-aid box: enamelled sheet, chipped at its corners, a faded cross, two catches and a handle.
fn first_aid(b: &mut Batch, f: &Local) {
    let coat = Color::rgb(176, 172, 154);
    b.mat = MAT_ENAMEL;
    sides(b, f, [5.8, 3.9], [5.8, 3.9], 0.0, 2.9, coat);
    sides(b, f, [5.6, 3.7], [5.6, 3.7], 2.9, 3.2, DARK);
    sides(b, f, [5.9, 4.0], [5.9, 4.0], 3.2, 4.6, coat.scaled(1.03));
    sides(b, f, [5.9, 4.0], [5.4, 3.5], 4.6, 5.0, coat.scaled(1.10));
    level(b, f, -5.4, 5.4, -3.5, 3.5, 5.0, coat.scaled(1.05));
    // rust where the enamel has chipped
    b.mat = MAT_PLAIN;
    for (s, t, long) in [(1.0, 1.0, 2.0), (-1.0, 1.0, 1.2), (-1.0, -1.0, 2.4)] {
        tri_pts(b, f.at(s * 5.93, 4.55, t * 4.03), f.at(s * (5.93 - long), 4.55, t * 4.03), f.at(s * 5.93, 3.3, t * 4.03), f.at(0.0, 4.0, 0.0), RUST);
        tri_pts(b, f.at(s * 5.43, 5.08, t * 3.53), f.at(s * (5.43 - long), 5.08, t * 3.53), f.at(s * 5.43, 5.08, t * (3.53 - long * 0.6)), f.at(0.0, 2.0, 0.0), RUST);
    }
    let red = Color::rgb(146, 66, 56);
    level(b, f, -2.6, 2.6, -0.85, 0.85, 5.14, red);
    level(b, f, -0.85, 0.85, -2.6, -0.85, 5.14, red);
    level(b, f, -0.85, 0.85, 0.85, 2.6, 5.14, red);
    b.mat = MAT_ENAMEL;
    for a in [-3.6f32, 3.6] {
        block(b, f, [a - 0.5, a + 0.5], [4.0, 4.4], [2.3, 4.0], TIN);
    }
    block(b, f, [-1.7, 1.7], [4.05, 4.45], [3.5, 3.9], DARK);
}

// Cartridges in a carton whose lid has torn off half way: `bullets` stand with their points up, shells with their brass.
fn rounds(b: &mut Batch, f: &Local, card: Color, tip: Color, bullets: bool) {
    let brass = Color::rgb(166, 144, 92);
    b.mat = MAT_PLAIN;
    sides(b, f, [5.0, 3.5], [5.0, 3.5], 0.0, 4.8, card);
    // the printed end and side
    let print = PAPER.scaled(0.94);
    for s in [-1.0f32, 1.0] {
        quad_pts(b, f.at(-3.2, 1.3, s * 3.55), f.at(3.2, 1.3, s * 3.55), f.at(3.2, 3.4, s * 3.55), f.at(-3.2, 3.4, s * 3.55), f.at(0.0, 2.0, 0.0), print);
        quad_pts(b, f.at(s * 5.05, 1.3, -2.2), f.at(s * 5.05, 1.3, 2.2), f.at(s * 5.05, 3.4, 2.2), f.at(s * 5.05, 3.4, -2.2), f.at(0.0, 2.0, 0.0), print);
    }
    // what is left of the lid, its edge torn, and one end of it lifted
    let top = card.scaled(1.10);
    let edge = [0.7f32, 1.5, 0.3, 1.2];
    for k in 0..3 {
        let (d0, d1) = (-3.5 + 7.0 * k as f32 / 3.0, -3.5 + 7.0 * (k + 1) as f32 / 3.0);
        quad_pts(b, f.at(edge[k], 5.4, d0), f.at(5.0, 4.8, d0), f.at(5.0, 4.8, d1), f.at(edge[k + 1], 5.4, d1), f.at(3.0, 0.0, 0.0), top);
    }
    // the tray, and the walls round it from inside
    level(b, f, -4.8, 4.8, -3.3, 3.3, 3.0, DARK);
    let deep = card.scaled(0.62);
    for s in [-1.0f32, 1.0] {
        quad_pts(b, f.at(-4.8, 3.0, s * 3.3), f.at(2.0, 3.0, s * 3.3), f.at(2.0, 4.8, s * 3.3), f.at(-4.8, 4.8, s * 3.3), f.at(0.0, 4.0, s * 5.0), deep);
        level(b, f, -5.0, 5.0, s * 3.5, s * 3.3, 4.8, top);
    }
    quad_pts(b, f.at(-4.8, 3.0, -3.3), f.at(-4.8, 3.0, 3.3), f.at(-4.8, 4.8, 3.3), f.at(-4.8, 4.8, -3.3), f.at(-7.0, 4.0, 0.0), deep);
    level(b, f, -5.0, -4.8, -3.5, 3.5, 4.8, top);
    for i in 0..3 {
        for k in 0..3 {
            if i == 2 && k == 1 {
                continue; // one is gone
            }
            let (a, d) = (-3.75 + 1.95 * i as f32, -2.1 + 2.1 * k as f32);
            let r = 0.72;
            let c = [f.at(a - r, 3.0, d - r), f.at(a + r, 3.0, d - r), f.at(a + r, 3.0, d + r), f.at(a - r, 3.0, d + r)];
            let peak = f.at(a, if bullets { 5.2 } else { 4.6 }, d);
            if bullets {
                b.mat = MAT_ENAMEL;
                for j in 0..4 {
                    tri_pts(b, c[j], c[(j + 1) % 4], peak, f.at(a, 3.0, d), if j % 2 == 0 { tip } else { tip.scaled(0.86) });
                }
            } else {
                b.mat = MAT_PLAIN;
                block(b, f, [a - r, a + r], [d - r, d + r], [3.0, 4.1], tip);
                b.mat = MAT_ENAMEL;
                level(b, f, a - r * 0.8, a + r * 0.8, d - r * 0.8, d + r * 0.8, 4.24, brass);
            }
        }
    }
}

// A sealed pouch: thin at both ends, `thick` in the middle (1: a meal, less: a bar in its wrapper), with a printed band.
fn pouch(b: &mut Batch, f: &Local, thick: f32, skin: Color, print: Color) {
    b.mat = MAT_ENAMEL;
    // (how far along, how high, how wide)
    let rows: [[f32; 3]; 6] = [[-4.5, 0.35, 2.9], [-3.8, 0.4, 2.8], [-1.7, 3.0 * thick, 2.95], [1.5, 3.3 * thick, 3.0], [3.7, 0.5, 2.8], [4.5, 0.4, 2.9]];
    for k in 0..5 {
        let (p, q) = (rows[k], rows[k + 1]);
        let mid = f.at((p[0] + q[0]) * 0.5, 0.0, 0.0);
        let col = if k == 2 { print } else if k == 0 || k == 4 { skin.scaled(0.84) } else { skin };
        for s in [-1.0f32, 1.0] {
            // from the middle down to the seam at the side
            quad_pts(b, f.at(p[0], p[1], 0.0), f.at(q[0], q[1], 0.0), f.at(q[0], q[1] * 0.82, s * q[2] * 0.62), f.at(p[0], p[1] * 0.82, s * p[2] * 0.62), mid, col.scaled(if s > 0.0 { 1.0 } else { 0.95 }));
            quad_pts(b, f.at(p[0], p[1] * 0.82, s * p[2] * 0.62), f.at(q[0], q[1] * 0.82, s * q[2] * 0.62), f.at(q[0], 0.0, s * q[2]), f.at(p[0], 0.0, s * p[2]), mid, col.scaled(0.9));
        }
    }
    for s in [-1.0f32, 1.0] {
        let r = if s < 0.0 { rows[0] } else { rows[5] };
        quad_pts(b, f.at(r[0], 0.0, -r[2]), f.at(r[0], 0.0, r[2]), f.at(r[0], r[1], r[2] * 0.62), f.at(r[0], r[1], -r[2] * 0.62), f.at(0.0, 0.0, 0.0), skin.scaled(0.7));
    }
}

// A cardboard box lying on its back, pressed in at one corner, its flap open.
fn carton(b: &mut Batch, f: &Local, card: Color, print: Color) {
    b.mat = MAT_PLAIN;
    let (l, w, h) = (4.3, 2.9, 2.9);
    let top = [f.at(-l, h, -w), f.at(l, h, -w), f.at(l, h - 0.9, w), f.at(-l, h, w)];
    let foot = [f.at(-l, 0.0, -w), f.at(l, 0.0, -w), f.at(l, 0.0, w), f.at(-l, 0.0, w)];
    let mid = f.at(0.0, 1.4, 0.0);
    for k in 0..4 {
        let n = (k + 1) % 4;
        quad_pts(b, foot[k], foot[n], top[n], top[k], mid, card.scaled(if k % 2 == 0 { 0.92 } else { 0.8 }));
    }
    quad_pts(b, top[0], top[1], top[2], top[3], mid, card);
    // the printed front: a picture and a line under it, on a sheet that lies a little over the card
    let on = |a: f32, d: f32| {
        let dent = ((a + l) / (2.0 * l)).max(0.0) * ((d + w) / (2.0 * w)).max(0.0) * 0.9;
        f.at(a, h + 0.12 - dent, d)
    };
    quad_pts(b, on(-3.4, -2.2), on(0.6, -2.2), on(0.6, 2.2), on(-3.4, 2.2), mid, print);
    quad_pts(b, on(1.4, -2.2), on(2.0, -2.2), on(2.0, 1.6), on(1.4, 1.6), mid, PAPER);
    quad_pts(b, on(2.6, -2.2), on(3.0, -2.2), on(3.0, 0.4), on(2.6, 0.4), mid, PAPER);
    // the flap hangs out at its end, seen from both sides
    let (p, q) = (f.at(-l, h, -w * 0.9), f.at(-l, h, w * 0.9));
    let (r, s) = (f.at(-4.5, h - 1.5, w * 0.8), f.at(-4.5, h - 1.5, -w * 0.8));
    quad_pts(b, p, q, r, s, mid, card.scaled(1.08));
}

// ---- the rest -------------------------------------------------------------------------------------------------------------

// A bar from a0 to a1, from height h0 to h1 and `w` to each side at its first end, and as `to` says at its other: bottom, top and half width.
pub fn bar(b: &mut Batch, f: &Local, a0: f32, a1: f32, from: [f32; 3], to: [f32; 3], col: Color) {
    let p = |a: f32, q: [f32; 3], up: usize, s: f32| f.at(a, q[up], s * q[2]);
    let mid = f.at((a0 + a1) * 0.5, (from[0] + from[1] + to[0] + to[1]) * 0.25, 0.0);
    for s in [-1.0f32, 1.0] {
        quad_pts(b, p(a0, from, 0, s), p(a1, to, 0, s), p(a1, to, 1, s), p(a0, from, 1, s), mid, col);
    }
    quad_pts(b, p(a0, from, 1, -1.0), p(a1, to, 1, -1.0), p(a1, to, 1, 1.0), p(a0, from, 1, 1.0), mid, col.scaled(1.08));
    for (a, q) in [(a0, from), (a1, to)] {
        quad_pts(b, p(a, q, 0, -1.0), p(a, q, 0, 1.0), p(a, q, 1, 1.0), p(a, q, 1, -1.0), mid, col.scaled(0.85));
    }
}

// Nails out of a torn carton.
fn nails(b: &mut Batch, f: &Local) {
    let iron = Color::rgb(128, 118, 108);
    b.mat = MAT_PLAIN;
    let card = Color::rgb(148, 126, 96);
    let g = Local { origin: f.at(-1.6, 0.0, 0.2), front: f.front, up: f.up, side: f.side };
    sides(b, &g, [2.4, 1.8], [2.5, 1.9], 0.0, 2.6, card);
    level(b, &g, -2.4, 2.4, -1.8, 1.8, 1.9, iron.scaled(0.55));
    for (k, (a, d, turn)) in [(1.6f32, 1.9f32, 0.4f32), (2.0, -0.4, -0.5), (1.4, -1.9, 0.15), (2.6, 0.9, 1.1), (-2.4, 0.4, 0.7), (-1.2, 0.0, -0.3), (-1.9, 0.9, 0.2)].iter().enumerate() {
        let high = if k < 4 { 0.12 } else { 2.05 };
        let (u, v) = (cos(*turn) * 1.7, sin(*turn) * 1.7);
        let (p, q) = (f.at(a - u, high, d - v), f.at(a + u, high, d + v));
        let up = f.up * 0.0026;
        let side = (q - p).normalized().cross(f.up) * 0.0024;
        // a roof of two sides: all one sees of so thin a thing
        quad_pts(b, p - side, q - side, q + up, p + up, p - f.up, iron);
        quad_pts(b, p + side, q + side, q + up, p + up, p - f.up, iron.scaled(0.8));
    }
}

// A bent sheet, a length of pipe and a bracket.
fn scrap(b: &mut Batch, f: &Local) {
    b.mat = MAT_ENAMEL;
    let sheet = Color::rgb(124, 122, 114);
    quad_pts(b, f.at(-4.3, 0.1, -2.4), f.at(0.4, 0.2, -2.7), f.at(0.9, 0.2, 2.2), f.at(-3.9, 0.1, 2.5), f.at(0.0, -3.0, 0.0), sheet);
    b.mat = MAT_PLAIN;
    quad_pts(b, f.at(0.4, 0.2, -2.7), f.at(2.6, 2.0, -2.4), f.at(3.0, 1.7, 1.9), f.at(0.9, 0.2, 2.2), f.at(2.0, -3.0, 0.0), RUST);
    quad_pts(b, f.at(0.4, 0.2, -2.7), f.at(2.6, 2.0, -2.4), f.at(3.0, 1.7, 1.9), f.at(0.9, 0.2, 2.2), f.at(1.0, 6.0, 0.0), RUST.scaled(0.7));
    link(b, f.at(-3.8, 0.95, 1.7), f.at(1.2, 0.95, -1.6), 0.8, 0.8, Color::rgb(108, 100, 92));
    link(b, f.at(1.2, 0.95, -1.6), f.at(1.5, 2.6, -1.8), 0.8, 0.8, Color::rgb(116, 104, 92));
    bar(b, f, -3.2, 0.2, [1.5, 2.2, 0.5], [1.7, 2.4, 0.5], RUST.scaled(1.1));
}

// ---- food -----------------------------------------------------------------------------------------------------------------

// The same place moved to (a, h, d) and swung round the upright by `angle`.
pub fn swung(f: &Local, a: f32, h: f32, d: f32, angle: f32) -> Local {
    let (c, s) = (cos(angle), sin(angle));
    Local { origin: f.at(a, h, d), front: f.front * c + f.side * s, up: f.up, side: f.side * c - f.front * s }
}

// A flat thing of this outline (each point along and across, all seen from the middle) from height h0 to h1, its head `taper` times as wide.
pub fn cut(b: &mut Batch, f: &Local, outline: &[[f32; 2]], h0: f32, h1: f32, taper: f32, face: Color, edge: Color) {
    let n = outline.len();
    let mut c = [0.0f32, 0.0];
    for p in outline.iter() {
        c = [c[0] + p[0] / n as f32, c[1] + p[1] / n as f32];
    }
    let head = |p: [f32; 2]| f.at(c[0] + (p[0] - c[0]) * taper, h1, c[1] + (p[1] - c[1]) * taper);
    let mid = f.at(c[0], (h0 + h1) * 0.5, c[1]);
    for k in 0..n {
        let (p, q) = (outline[k], outline[(k + 1) % n]);
        quad_pts(b, f.at(p[0], h0, p[1]), f.at(q[0], h0, q[1]), head(q), head(p), mid, edge);
        tri_pts(b, f.at(c[0], h1, c[1]), head(p), head(q), mid, face);
    }
}

// An apple gone soft on one side, its stalk dry.
fn apple(b: &mut Batch, f: &Local) {
    let skin = Color::rgb(142, 70, 54);
    let bruise = Color::rgb(146, 104, 64);
    turned(b, f, &[
        ([1.1, 0.0], [2.2, 0.7], skin.scaled(0.85), MAT_ENAMEL),
        ([2.2, 0.7], [2.55, 2.2], skin, MAT_ENAMEL),
        ([2.55, 2.2], [2.4, 3.8], skin.scaled(1.05), MAT_ENAMEL),
        ([2.4, 3.8], [1.6, 4.8], skin.scaled(1.1), MAT_ENAMEL),
        ([1.6, 4.8], [0.4, 4.4], skin.scaled(0.8), MAT_PLAIN),
    ], 2, 1, 2, bruise);
    lid(b, f, 0.4, 4.4, skin.scaled(0.6), MAT_PLAIN);
    link(b, f.at(0.0, 4.3, 0.0), f.at(0.6, 6.0, 0.1), 0.22, 0.2, Color::rgb(86, 68, 48));
}

// A pear, russet where it has lain.
fn pear(b: &mut Batch, f: &Local) {
    let skin = Color::rgb(148, 146, 80);
    let russet = Color::rgb(128, 102, 62);
    turned(b, f, &[
        ([1.6, 0.0], [2.9, 1.1], skin.scaled(0.86), MAT_PLAIN),
        ([2.9, 1.1], [3.05, 2.6], skin, MAT_PLAIN),
        ([3.05, 2.6], [2.0, 4.4], skin.scaled(1.05), MAT_PLAIN),
        ([2.0, 4.4], [1.35, 5.9], skin.scaled(1.08), MAT_PLAIN),
        ([1.35, 5.9], [0.8, 6.7], skin, MAT_PLAIN),
    ], 1, 0, 3, russet);
    lid(b, f, 0.8, 6.7, russet, MAT_PLAIN);
    link(b, f.at(0.0, 6.6, 0.0), f.at(0.7, 8.1, 0.0), 0.24, 0.18, Color::rgb(82, 66, 46));
}

// A stale loaf, its heel cut off: the crumb shows at one end, mould at the other.
fn loaf(b: &mut Batch, f: &Local) {
    let crust = Color::rgb(140, 104, 68);
    let crumb = Color::rgb(176, 160, 124);
    b.mat = MAT_PLAIN;
    // (how far along, half its width, its height)
    let rows: [[f32; 3]; 5] = [[-7.0, 2.5, 3.6], [-5.2, 3.2, 5.2], [0.0, 3.4, 5.7], [4.8, 3.3, 5.3], [7.2, 2.2, 3.4]];
    let ring = |r: [f32; 3]| [[-r[1] * 0.9, 0.0], [-r[1], r[2] * 0.55], [-r[1] * 0.6, r[2]], [r[1] * 0.6, r[2]], [r[1], r[2] * 0.55], [r[1] * 0.9, 0.0]];
    let tone = [0.82f32, 0.98, 1.14, 0.98, 0.82];
    for k in 0..4 {
        let (p, q) = (rows[k], rows[k + 1]);
        let (u, v) = (ring(p), ring(q));
        let mid = f.at((p[0] + q[0]) * 0.5, 2.0, 0.0);
        for i in 0..5 {
            let col = if k == 3 && i == 3 { Color::rgb(118, 122, 100) } else { crust.scaled(tone[i]) };
            quad_pts(b, f.at(p[0], u[i][1], u[i][0]), f.at(q[0], v[i][1], v[i][0]), f.at(q[0], v[i + 1][1], v[i + 1][0]), f.at(p[0], u[i + 1][1], u[i + 1][0]), mid, col);
        }
    }
    for (r, col) in [(rows[0], crumb), (rows[4], crust.scaled(0.86))] {
        let u = ring(r);
        for i in 1..5 {
            tri_pts(b, f.at(r[0], u[0][1], u[0][0]), f.at(r[0], u[i][1], u[i][0]), f.at(r[0], u[i + 1][1], u[i + 1][0]), f.at(0.0, 2.0, 0.0), col);
        }
    }
    // the cuts across its top
    for a in [-3.2f32, 0.2, 3.4] {
        let top = |x: f32| if x < 0.0 { 5.7 + x * 0.096 + 0.16 } else { 5.7 - x * 0.083 + 0.16 };
        quad_pts(b, f.at(a - 0.9, top(a - 0.9), -1.8), f.at(a - 0.1, top(a - 0.1), -1.8), f.at(a + 0.9, top(a + 0.9), 1.8), f.at(a + 0.1, top(a + 0.1), 1.8), f.at(a, 0.0, 0.0), crumb.scaled(0.95));
    }
}

// A wedge of hard cheese in its wax, sweating, with holes.
fn cheese(b: &mut Batch, f: &Local) {
    let paste = Color::rgb(180, 156, 90);
    let wax = Color::rgb(136, 78, 58);
    b.mat = MAT_PLAIN;
    cut(b, f, &[[-3.5, -3.55], [4.9, -0.35], [4.9, 0.35], [-3.5, 3.55]], 0.0, 4.3, 1.0, paste, paste.scaled(0.9));
    cut(b, f, &[[-4.4, -3.8], [-3.55, -3.75], [-3.55, 3.75], [-4.4, 3.8]], 0.0, 4.55, 1.0, wax.scaled(1.1), wax);
    for (a, d, r) in [(-1.8f32, -0.9f32, 0.9f32), (0.9, 0.5, 0.65), (-1.2, 1.6, 0.45), (2.7, -0.2, 0.35)] {
        cut(b, f, &[[a - r, d], [a - r * 0.3, d - r], [a + r * 0.8, d - r * 0.5], [a + r * 0.6, d + r * 0.8], [a - r * 0.5, d + r * 0.7]], 4.3, 4.44, 1.0, paste.scaled(0.7), paste.scaled(0.7));
    }
    // and on the sides of the cut, a little proud of them
    for s in [-1.0f32, 1.0] {
        let p = |a: f32, h: f32| f.at(a, h, s * (3.55 - (a + 3.5) * 0.381 + 0.14));
        for (a, h, r) in [(-1.4f32, 1.7f32, 0.8f32), (1.6, 2.8, 0.5)] {
            quad_pts(b, p(a - r, h), p(a, h - r), p(a + r, h), p(a, h + r), f.at(0.0, h, 0.0), paste.scaled(0.68));
        }
    }
}

// A jar of jam from somebody's kitchen: dark fruit, a paper label, a cloth over the lid tied with string.
fn preserve(b: &mut Batch, f: &Local) {
    let jam = Color::rgb(108, 50, 60);
    let cloth = Color::rgb(150, 92, 80);
    turned(b, f, &[
        ([3.1, 0.0], [3.2, 1.9], jam, MAT_ENAMEL),
        ([3.28, 1.9], [3.28, 3.5], PAPER.scaled(0.9), MAT_PLAIN),
        ([3.2, 3.5], [3.2, 4.6], jam, MAT_ENAMEL),
        ([3.2, 4.6], [2.5, 5.3], jam.scaled(1.1), MAT_ENAMEL),
        ([3.3, 5.0], [2.7, 6.2], cloth.scaled(0.86), MAT_PLAIN),
        ([2.7, 6.2], [2.8, 6.6], Color::rgb(108, 86, 60), MAT_PLAIN),
        ([2.8, 6.6], [2.3, 7.1], cloth, MAT_PLAIN),
    ], 1, 6, 4, jam);
    lid(b, f, 2.3, 7.1, cloth.scaled(1.04), MAT_PLAIN);
}

// A berry: eight faces.
fn berry(b: &mut Batch, f: &Local, a: f32, h: f32, d: f32, r: f32, col: Color) {
    let mid = f.at(a, h, d);
    let ring = [f.at(a + r, h, d), f.at(a, h, d + r), f.at(a - r, h, d), f.at(a, h, d - r)];
    for k in 0..4 {
        tri_pts(b, f.at(a, h + r, d), ring[k], ring[(k + 1) % 4], mid, col.scaled(if k % 2 == 0 { 1.1 } else { 0.95 }));
        tri_pts(b, f.at(a, h - r, d), ring[k], ring[(k + 1) % 4], mid, col.scaled(0.75));
    }
}

// A handful of wild berries on the leaves they were carried in.
fn berries(b: &mut Batch, f: &Local) {
    let leaf = Color::rgb(92, 104, 66);
    let red = Color::rgb(130, 52, 54);
    let ripe = Color::rgb(82, 46, 62);
    b.mat = MAT_PLAIN;
    for (k, turn) in [0.3f32, 2.2, 4.3].iter().enumerate() {
        let g = swung(f, 0.0, 0.0, 0.0, *turn);
        cut(b, &g, &[[0.2, 0.0], [2.2, -1.7], [4.65, 0.0], [2.4, 1.5]], -0.08, 0.3 + 0.15 * k as f32, 0.96, leaf.scaled(1.0 + 0.1 * k as f32 - 0.1), leaf.scaled(0.7));
    }
    for (a, d, h, col) in [(-1.9f32, -1.2f32, 1.6f32, red), (0.2, -2.1, 1.5, ripe), (1.9, -0.7, 1.6, red), (1.5, 1.5, 1.7, ripe), (-0.5, 1.9, 1.5, red), (-2.3, 0.9, 1.6, ripe), (-0.3, -0.3, 2.0, red), (-0.9, 0.3, 3.8, red), (0.8, -0.6, 3.6, ripe), (0.4, 1.0, 3.5, red)] {
        berry(b, f, a, h, d, 1.4, col);
    }
}

// Three mushrooms pulled out with their feet: two stand, one lies.
fn mushrooms(b: &mut Batch, f: &Local) {
    let stem = Color::rgb(172, 160, 132);
    let skin = Color::rgb(130, 96, 66);
    b.mat = MAT_PLAIN;
    for (a, d, tall, r, tone) in [(-0.6f32, -2.2f32, 5.0f32, 2.9f32, 1.0f32), (2.7, 0.9, 3.6, 2.3, 1.12)] {
        let g = swung(f, a, 0.0, d, 0.0);
        block(b, &g, [-0.7, 0.7], [-0.7, 0.7], [-0.12, tall], stem);
        let col = skin.scaled(tone);
        turned(b, &g, &[
            ([0.7, tall - 0.4], [r, tall], stem.scaled(0.7), MAT_PLAIN),
            ([r, tall], [r * 0.7, tall + 1.3], col, MAT_PLAIN),
        ], 9, 0, 0, col);
        lid(b, &g, r * 0.7, tall + 1.3, col.scaled(1.1), MAT_PLAIN);
    }
    // the one on its side, gills towards one
    bar(b, &swung(f, 0.0, 0.0, 3.0, 0.0), -3.4, 0.4, [0.1, 1.5, 0.7], [1.2, 2.4, 0.6], stem.scaled(0.92));
    link(b, f.at(0.3, 1.9, 3.0), f.at(1.8, 1.9, 3.0), 2.0, 0.9, skin.scaled(0.9));
}

// A slice of the loaf with jam spread on it, or with two pieces of cheese.
fn slice(b: &mut Batch, f: &Local, jam: bool) {
    let crust = Color::rgb(136, 100, 66);
    let crumb = Color::rgb(176, 158, 120);
    b.mat = MAT_PLAIN;
    let shape: [[f32; 2]; 8] = [[-4.6, -3.0], [-4.0, -3.4], [2.6, -3.4], [4.8, -2.0], [4.3, 0.0], [4.8, 2.0], [2.6, 3.4], [-4.4, 3.2]];
    cut(b, f, &shape, 0.0, 1.9, 1.0, crumb, crust);
    if jam {
        let red = Color::rgb(122, 48, 52);
        b.mat = MAT_ENAMEL;
        cut(b, f, &[[-3.6, -2.2], [-1.0, -2.8], [1.2, -1.9], [3.6, -1.7], [3.2, 0.5], [3.7, 2.0], [1.4, 2.5], [-0.8, 1.6], [-3.3, 2.3], [-2.8, 0.1]], 1.9, 2.45, 0.92, red, red.scaled(0.75));
    } else {
        let yellow = Color::rgb(178, 150, 82);
        cut(b, f, &[[-3.9, -2.7], [0.2, -2.9], [0.8, 2.3], [-3.5, 2.6]], 1.9, 2.75, 0.97, yellow, yellow.scaled(0.8));
        cut(b, &swung(f, 2.0, 0.0, 0.2, 0.35), &[[-1.8, -2.1], [1.6, -2.2], [1.7, 1.9], [-1.6, 2.0]], 1.9, 3.1, 0.97, yellow.scaled(1.08), yellow.scaled(0.75));
    }
}

// ---- materials and small things ---------------------------------------------------------------------------------------

// Two weathered boards and an offcut, broken off with their nails still in them.
fn planks(b: &mut Batch, f: &Local) {
    let grey = Color::rgb(128, 112, 92);
    let brown = Color::rgb(142, 114, 82);
    let raw = Color::rgb(160, 134, 98);
    b.mat = MAT_PLAIN;
    cut(b, f, &[[-10.6, -3.5], [8.8, -3.4], [7.2, -2.3], [10.6, -1.5], [8.4, -0.4], [-10.7, -0.5]], 0.0, 1.7, 1.0, grey, raw.scaled(0.8));
    cut(b, f, &[[-9.0, 0.3], [-7.4, 1.4], [-9.4, 2.2], [-7.9, 3.4], [9.6, 3.5], [9.7, 0.4]], 0.0, 1.6, 1.0, brown, raw);
    let g = swung(f, 0.4, 0.0, 0.0, 0.2);
    cut(b, &g, &[[-9.2, -1.6], [8.6, -1.7], [9.8, -0.6], [8.0, 0.3], [9.0, 1.3], [-9.2, 1.4]], 1.7, 3.4, 1.0, grey.scaled(1.1), raw.scaled(0.92));
    let iron = Color::rgb(104, 80, 66);
    for (a, d) in [(-6.6f32, -0.2f32), (-5.2, 0.6), (6.0, -0.5)] {
        link(b, g.at(a, 3.3, d), g.at(a + 0.3, 4.6, d + 0.2), 0.2, 0.2, iron);
        level(b, &g, a - 0.15, a + 0.75, d - 0.25, d + 0.65, 4.72, iron.scaled(1.15));
    }
}

// Torn sheeting, folded as well as it would go, one with a faded stripe.
fn rags(b: &mut Batch, f: &Local) {
    let linen = Color::rgb(162, 154, 134);
    let drab = Color::rgb(132, 126, 108);
    b.mat = MAT_PLAIN;
    cut(b, f, &[[-5.2, -4.2], [1.0, -3.8], [5.3, -4.3], [4.8, 1.0], [5.2, 3.9], [0.5, 4.4], [-5.0, 3.6], [-4.4, 0.0]], 0.0, 0.9, 0.95, drab, drab.scaled(0.8));
    let g = swung(f, 0.2, 0.0, 0.1, 0.22);
    cut(b, &g, &[[-4.3, -3.2], [4.0, -3.4], [3.6, -0.6], [4.4, 2.9], [-3.9, 3.1], [-3.5, 0.3]], 0.9, 1.8, 0.95, linen, linen.scaled(0.8));
    let h = swung(f, -0.5, 0.0, 0.2, -0.3);
    cut(b, &h, &[[-3.5, -2.3], [2.9, -2.6], [3.4, 2.0], [-0.5, 2.6], [-3.2, 1.8]], 1.8, 2.7, 0.92, linen.scaled(1.08), linen.scaled(0.84));
    let stripe = Color::rgb(98, 108, 120);
    level(b, &h, -2.9, 2.7, -1.2, -0.3, 2.82, stripe);
    level(b, &h, -2.9, 2.8, 0.2, 0.5, 2.82, stripe);
    // a strip torn off hangs over the edge
    let p = |a: f32, high: f32, d: f32| h.at(a, high, d);
    quad_pts(b, p(1.0, 2.86, 1.9), p(2.4, 2.86, 2.1), p(3.0, 0.1, 4.0), p(1.7, 0.1, 4.1), p(1.0, 0.0, 0.0), linen.scaled(0.96));
}

// A card spool of twine, half used, its end trailing.
fn twine(b: &mut Batch, f: &Local) {
    let card = Color::rgb(108, 88, 66);
    let cord = Color::rgb(166, 146, 106);
    turned(b, f, &[
        ([3.6, 0.0], [3.6, 0.8], card, MAT_PLAIN),
        ([2.6, 0.8], [3.3, 2.3], cord.scaled(0.86), MAT_PLAIN),
        ([3.3, 2.3], [3.0, 3.6], cord, MAT_PLAIN),
        ([3.0, 3.6], [2.4, 6.0], cord.scaled(1.06), MAT_PLAIN),
        ([2.4, 6.0], [2.4, 6.6], card.scaled(0.8), MAT_PLAIN),
        ([3.6, 6.6], [3.6, 7.4], card, MAT_PLAIN),
    ], 9, 0, 0, card);
    lid(b, f, 3.6, 7.4, card.scaled(1.18), MAT_PLAIN);
    level(b, f, -0.9, 0.9, -0.9, 0.9, 7.55, card.scaled(0.5));
    link(b, f.at(2.9, 3.0, 0.8), f.at(3.6, 0.25, 0.6), 0.22, 0.22, cord);
}

// A roll of cloth tape, flat, its end peeled up.
fn tape(b: &mut Batch, f: &Local) {
    let silver = Color::rgb(128, 130, 124);
    let core = Color::rgb(142, 114, 80);
    let p = |k: usize, r: f32, h: f32| {
        let a = k as f32 * 0.628319;
        f.at(r * cos(a), h, r * sin(a))
    };
    b.mat = MAT_PLAIN;
    for k in 0..10 {
        let mid = p(k, 3.4, 1.3).lerp(p(k + 1, 3.4, 1.3), 0.5);
        quad_pts(b, p(k, 4.4, 0.0), p(k + 1, 4.4, 0.0), p(k + 1, 4.4, 2.6), p(k, 4.4, 2.6), mid, silver.scaled(0.82));
        quad_pts(b, p(k, 4.4, 2.6), p(k + 1, 4.4, 2.6), p(k + 1, 2.9, 2.6), p(k, 2.9, 2.6), mid, silver.scaled(1.05));
        quad_pts(b, p(k, 2.9, 2.6), p(k + 1, 2.9, 2.6), p(k + 1, 2.3, 2.85), p(k, 2.3, 2.85), mid, core);
        // the inside of the core, seen from the middle
        quad_pts(b, p(k, 2.3, 0.0), p(k + 1, 2.3, 0.0), p(k + 1, 2.3, 2.85), p(k, 2.3, 2.85), p(k, 9.0, 1.3), core.scaled(0.7));
    }
    let (lo, hi) = (p(1, 4.55, 0.3), p(1, 4.55, 2.4));
    let end = f.at(4.6, 0.0, -0.6);
    for behind in [f.at(0.0, 1.0, 0.0), f.at(9.0, 1.0, 6.0)] {
        quad_pts(b, lo, hi, end + f.up * 0.017 - f.front * 0.001, end, behind, silver.scaled(1.1));
    }
}

// Two large cells out of a torch, one rusty at its end.
fn cells(b: &mut Batch, f: &Local) {
    let coat = Color::rgb(78, 82, 78);
    let band = Color::rgb(146, 106, 68);
    b.mat = MAT_ENAMEL;
    for (a, d, turn, foot) in [(-0.2f32, -1.5f32, 0.03f32, TIN), (0.1, 1.45, -0.08, RUST)] {
        let g = swung(f, a, 0.0, d, turn);
        let p = |x: f32| g.at(x, 1.33, 0.0);
        link(b, p(-4.0), p(-3.5), 1.3, 1.3, foot);
        link(b, p(-3.5), p(1.2), 1.4, 1.4, coat);
        link(b, p(1.2), p(3.7), 1.38, 1.28, band);
        link(b, p(3.7), p(4.2), 0.5, 0.5, TIN.scaled(1.1));
    }
}

// A used bar of soap, cracked.
fn soap(b: &mut Batch, f: &Local) {
    let pale = Color::rgb(156, 166, 144);
    b.mat = MAT_ENAMEL;
    let shape: [[f32; 2]; 8] = [[-4.9, -2.0], [-3.8, -3.1], [3.6, -3.1], [4.9, -1.8], [4.8, 2.0], [3.6, 3.1], [-3.9, 3.0], [-5.0, 1.7]];
    cut(b, f, &shape, 0.0, 1.9, 1.0, pale, pale.scaled(0.86));
    cut(b, f, &shape, 1.9, 3.0, 0.84, pale.scaled(1.06), pale.scaled(0.96));
    cut(b, f, &[[-2.4, 0.0], [-1.4, -1.3], [1.4, -1.3], [2.4, 0.0], [1.4, 1.3], [-1.4, 1.3]], 3.0, 3.16, 0.95, pale.scaled(0.82), pale.scaled(0.75));
    quad_pts(b, f.at(2.3, 3.12, -2.5), f.at(2.7, 3.12, -2.5), f.at(3.6, 3.12, 0.3), f.at(3.4, 3.12, 0.4), f.at(2.5, 0.0, 0.0), pale.scaled(0.6));
}

// Bolts for the crossbow, their vanes a faded red.
fn bolts(b: &mut Batch, f: &Local) {
    let wood = Color::rgb(152, 124, 88);
    let iron = Color::rgb(140, 138, 134);
    let red = Color::rgb(152, 72, 56);
    b.mat = MAT_PLAIN;
    for (a, d, turn) in [(0.2f32, -1.35f32, 0.02f32), (-0.3, 0.0, -0.03), (0.5, 1.35, -0.02)] {
        let g = swung(f, a, 0.0, d, turn);
        let below = g.at(0.0, -2.0, 0.0);
        for s in [-1.0f32, 1.0] {
            quad_pts(b, g.at(-4.6, 0.05, s * 0.32), g.at(4.2, 0.05, s * 0.32), g.at(4.2, 0.75, 0.0), g.at(-4.6, 0.75, 0.0), below, wood.scaled(1.0 - 0.1 * s));
            // the point
            tri_pts(b, g.at(4.0, 0.05, s * 0.72), g.at(6.0, 0.35, 0.0), g.at(4.0, 0.85, 0.0), below, iron.scaled(1.0 + 0.12 * s));
            tri_pts(b, g.at(-4.8, 0.3, s * 0.3), g.at(-1.8, 0.3, s * 0.3), g.at(-4.8, 0.3, s * 1.1), below, red);
        }
        tri_pts(b, g.at(-4.7, 0.6, 0.0), g.at(-2.4, 0.6, 0.0), g.at(-4.7, 0.9, 0.0), g.at(-3.4, 0.7, 1.1), red.scaled(0.9));
        tri_pts(b, g.at(-4.7, 0.6, 0.0), g.at(-2.4, 0.6, 0.0), g.at(-4.7, 0.9, 0.0), g.at(-3.4, 0.7, -1.1), red.scaled(0.9));
        // the nock, and the thread that binds the vanes
        block(b, &g, [-5.2, -4.6], [-0.3, 0.3], [0.05, 0.65], DARK);
    }
}

// A bottle of fuel with a rag stuffed in its neck, the end of it hanging down.
fn fire_bottle(b: &mut Batch, f: &Local) {
    let glass = Color::rgb(96, 108, 76);
    let fuel = Color::rgb(118, 94, 56);
    let rag = Color::rgb(160, 146, 118);
    turned(b, f, &[
        ([2.8, 0.0], [2.9, 3.0], fuel, MAT_ENAMEL),
        ([2.98, 3.0], [2.98, 5.0], PAPER.scaled(0.8), MAT_PLAIN),
        ([2.9, 5.0], [2.9, 6.6], glass, MAT_ENAMEL),
        ([2.9, 6.6], [1.1, 9.4], glass.scaled(1.1), MAT_ENAMEL),
        ([1.1, 9.4], [1.1, 11.8], glass, MAT_ENAMEL),
    ], 1, 2, 3, fuel);
    turned(b, f, &[
        ([1.15, 11.6], [1.6, 12.6], rag.scaled(0.9), MAT_PLAIN),
        ([1.6, 12.6], [0.9, 14.0], rag, MAT_PLAIN),
    ], 9, 0, 0, rag);
    lid(b, f, 0.9, 14.0, Color::rgb(96, 70, 54), MAT_PLAIN);
    // the tail, seen from both sides
    let g = swung(f, 0.0, 0.0, 0.0, 1.0);
    let p = [g.at(1.3, 12.4, -0.8), g.at(1.3, 12.4, 0.8), g.at(2.6, 9.6, 1.2), g.at(2.5, 9.9, -0.8)];
    let q = [g.at(2.5, 9.9, -0.8), g.at(2.6, 9.6, 1.2), g.at(2.8, 5.8, 0.8), g.at(2.8, 6.8, -0.6)];
    for behind in [f.at(0.0, 8.0, 0.0), f.at(9.0, 14.0, 0.0)] {
        quad_pts(b, p[0], p[1], p[2], p[3], behind, rag);
        quad_pts(b, q[0], q[1], q[2], q[3], behind, Color::rgb(116, 90, 66));
    }
}

// A field flask in its worn cover. A strip of the cover is cut away, and how high the water stands behind it is how full it is; an empty one
// has its cap off.
fn canteen(b: &mut Batch, f: &Local, water: f32) {
    let cover = Color::rgb(104, 104, 76);
    let wet = Color::rgb(96, 128, 146);
    // flat: less deep than wide
    let flat = Local { origin: f.origin, front: f.front, up: f.up, side: f.side * 0.66 };
    let low = if water > 0.0 { wet } else { cover.scaled(0.92) };
    let high = if water > 5.0 { wet } else { cover };
    turned(b, &flat, &[
        ([3.4, 0.0], [4.5, 1.0], cover.scaled(0.75), MAT_PLAIN),
        ([4.6, 1.0], [4.6, 3.9], low, MAT_ENAMEL),
        ([4.6, 3.9], [4.6, 6.8], high, MAT_ENAMEL),
        ([4.6, 6.8], [1.5, 9.0], cover.scaled(1.1), MAT_PLAIN),
    ], 9, 0, 0, cover);
    turned(b, f, &[([1.4, 8.9], [1.4, 10.0], TIN, MAT_ENAMEL)], 9, 0, 0, TIN);
    lid(b, f, 1.4, 10.0, if water > 0.0 { TIN } else { DARK.scaled(0.6) }, MAT_ENAMEL);
    // the cover's flap with its snap, on both faces
    for s in [-1.0f32, 1.0] {
        quad_pts(b, f.at(-1.0, 6.2, s * 3.5), f.at(1.0, 6.2, s * 3.5), f.at(1.0, 8.0, s * 2.45), f.at(-1.0, 8.0, s * 2.45), f.at(0.0, 7.0, 0.0), cover.scaled(0.66));
    }
    let cap = if water > 0.0 { *f } else { Local { origin: f.at(3.3, -9.9, 3.1), front: f.front, up: f.up, side: f.side } };
    turned(b, &cap, &[([1.15, 9.9], [1.15, 11.3], DARK, MAT_ENAMEL)], 9, 0, 0, DARK);
    lid(b, &cap, 1.15, 11.3, DARK.scaled(1.2), MAT_ENAMEL);
    if water <= 0.0 {
        // the chain it hangs by
        for behind in [f.at(0.0, 5.0, 0.0), f.at(9.0, 5.0, 9.0)] {
            quad_pts(b, f.at(1.2, 9.5, 0.6), f.at(1.6, 9.5, 0.4), f.at(3.5, 1.4, 3.0), f.at(3.1, 1.4, 3.2), behind, TIN.scaled(0.8));
        }
    }
}
