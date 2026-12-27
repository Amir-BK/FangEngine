// upkeep - how well a building of the richer look has been looked after (docs/design/bleak.md, "How weathered"). A building is drawn once, as it
// was built; what the years did to it is laid on by its level: here for what is drawn (a letter gone, a torn awning, litter, dull paint), and in
// rooms.glsl for the patterns (peeling, rust, stains, moss). A world has one number, Pal::decay, and every building draws its own level by it.
// Only the picture: walls, doors, loot and rules know nothing of it.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use worldgen::hash::hash2;

use crate::gfx::Pal;

pub const LEFT: u8 = 0; // nobody has looked after it for years: the game's look
pub const WORN: u8 = 1; // lived in, and in need of paint
pub const KEPT: u8 = 2; // in good order

// The level of the building at (x, y): decay 0 has all KEPT, 50 all WORN, 100 all LEFT, between them some of each. A building's roll is its
// own, so a higher number never makes one of them better.
fn level(decay: u8, x: f64, y: f64) -> u8 {
    let d = decay.min(100) as f64 / 50.0;
    let roll = hash2(x.floor() as i32, y.floor() as i32, 7601);
    let worse = d.floor() as u8 + if roll < d - d.floor() { 1 } else { 0 };
    KEPT - worse.min(KEPT)
}

// The palette for the building at (x, y), where that is not the world's: `let own = upkeep::own(pal, x, y); let pal = own.as_ref().unwrap_or(pal);`
pub fn own(pal: &Pal, x: f64, y: f64) -> Option<Pal> {
    if !pal.rich || pal.decay >= 100 {
        return None;
    }
    let mut p = pal.clone();
    p.upkeep = level(pal.decay, x, y);
    p.decay = 100; // (what draws a part of it need not ask again)
    Some(p)
}

// How much of the wear is there, 1 to 0.
pub fn wear(pal: &Pal) -> f64 {
    1.0 - pal.upkeep as f64 * 0.5
}

pub fn left(pal: &Pal) -> bool {
    pal.upkeep == LEFT
}

// Tells the shader the level of what was drawn since triangle `first`: the material's highest bit says that there is one, the lowest two of the
// colour's red which. What has none is drawn as LEFT, so the game's own look is untouched. (MAT_PLAIN has no pattern, and that bit alone would
// be lost: a signed byte's -128 and -127 are one number to the graphics card.)
pub fn mark(b: &mut Batch, first: usize, pal: &Pal) {
    if left(pal) {
        return;
    }
    for t in first..b.colors.len().min(b.mats.len()) {
        if b.mats[t] != MAT_PLAIN {
            b.mats[t] |= 128;
            let c = b.colors[t];
            b.colors[t] = Color::rgb((c.r & 0xfc) | pal.upkeep, c.g, c.b);
        }
    }
    for (t, corners) in b.corner_colors.iter_mut() {
        // (soot has given these corners colours of their own)
        if *t as usize >= first {
            for c in corners.iter_mut() {
                *c = Color::rgb((c.r & 0xfc) | pal.upkeep, c.g, c.b);
            }
        }
    }
}
