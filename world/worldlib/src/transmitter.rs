// transmitter - the hall beside the radio tower (docs/design/landmarks.md, "The radio tower"): one of the houses of wharf.rs.
//
// So far each is a plain hall with a door, two windows and lockers (wharf.rs): what it is to become is in the design.

use fang::batch::{Batch, MAT_PLASTER};
use fang::color::Color;
use survival::item::{self, ItemId};
use worldgen::civic::{TRANSMITTER};
use worldgen::furnish::Piece;
use worldgen::houseplan::HousePlan;

use crate::civic::SERVICE;
use crate::gfx::Pal;
use crate::housewalk::HouseWalk;
use crate::obstacle::Obstacle;
use crate::town::{Frame, HouseSpec};
use crate::wharf;

// (kinds of rooms of its own: SERVICE + 70 to 74)

// Where the main switch is, as `wharf::piece` has places in the plan, and its height over the floor: the back wall of the ground floor, facing the
// front (survive_signal.rs).
pub const SWITCH: [f64; 3] = [440.0, 12.0, 44.0];
pub fn is(civic: u8) -> bool {
    civic == TRANSMITTER
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    s.storeys = 1;
    s.pitched = false;
    s
}

pub fn storey(_civic: u8) -> Option<f64> {
    None
}

pub fn wall_colour(pal: &Pal, s: &HouseSpec) -> Color {
    pal.walls[s.wi]
}

pub fn wall_material(_s: &HouseSpec) -> u8 {
    MAT_PLASTER
}

pub fn rise(_s: &HouseSpec) -> Option<f64> {
    None
}

pub fn plan(s: &HouseSpec) -> HousePlan {
    wharf::hall(s, SERVICE + s.civic)
}

pub fn furnish(_plan: &HousePlan, s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    wharf::furnish_hall(s, seed, floor, room, out);
}

pub fn fit(_h: &mut HouseWalk) {}

pub(crate) fn inside(_b: &mut Batch, _fr: &Frame, _pal: &Pal, _s: &HouseSpec) {}

pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    wharf::closed_as(b, fr, pal, s, &plan(s), 44.0, 38.0, near, ajar);
}

pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, _near: bool) {
    crate::town::roof_on(b, fr, pal, s, wall_material(s));
}

pub fn collision(_s: &HouseSpec, _obs: &mut Vec<Obstacle>) {}

pub fn room_colour(_pal: &Pal, _room: u8) -> Option<Color> {
    None
}

pub fn supplies(room: u8) -> Option<(u32, u32, &'static [ItemId])> {
    if room >= SERVICE && is(room - SERVICE) {
        Some((1, 2, &[item::TAPE, item::BATTERIES, item::WATER, item::SCRAP]))
    } else {
        None
    }
}
