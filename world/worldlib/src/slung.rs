// slung - the long guns that are not in the hands, on the figure's back: upright, muzzles up, one behind each shoulder, over the pack if there is one (the owner's wish: not crossed).
// They ride on the upper spine, so every pose carries them along. Drawn with the weapon in the hand (survive_fight.rs, fight_props), and on
// the figure in the inventory window (worldvk's invpics.rs). Checked by world/posecheck ("slung").

use fang::math::{Mat4, Vec3};
use survival::bag::{Cell, SECOND, SHOULDER};
use survival::fit::SLOTS;
use survival::item::{self, ItemId};
use survival::weapon;

use crate::character::Character;
use crate::game::Game;
use crate::people;
use crate::survive_fight::InHand;
use crate::survive_held;

const SPINE2: usize = 3;
const MIDDLE: f32 = 1.27; // how high the middle of a gun is, model metres
const LOWEST: f32 = 0.68; // and its butt at least
const ASIDE: f32 = 0.16; // from the middle of the back: a magazine reaches to there
const BUTT: f32 = 9.5; // from the fist back to the end of the stock, game units
const FLAT: f32 = 0.03; // half a gun's thickness and a little air

pub type Guns = [Option<(u8, [Option<ItemId>; SLOTS])>; 2];

// How far behind the middle of the legs the back ends, with a pack or without (people.rs), model metres.
fn behind(o: &people::Outfit) -> f32 {
    match o.pack {
        // the planar people (planar.rs) are slimmer, and their largest pack has its depth in the middle, where no gun hangs
        people::PACK_HIKING if o.body != people::BODY_CLASSIC => 0.3,
        people::PACK_NONE if o.body == people::BODY_MAN => 0.115,
        people::PACK_NONE if o.body == people::BODY_WOMAN => 0.1,
        people::PACK_DAYPACK => 0.298,
        people::PACK_FIELD => 0.3,
        people::PACK_HIKING => 0.363,
        people::PACK_TACTICAL => 0.328,
        _ => 0.128,
    }
}

// Where the fist would be, the way of the muzzle and the gun's top, in the model's space as the bones are now.
pub fn place(ch: &Character, w: u8, second: bool) -> Option<(Vec3, Vec3, Vec3)> {
    let bones = ch.bones();
    if bones.len() <= SPINE2 || ch.rig().is_some() {
        return None; // (the parachute is there)
    }
    let (end, _) = survive_held::muzzle_of(w)?;
    let k = 1.0 / ch.units_per_metre();
    let side = if second { 1.0 } else { -1.0 }; // +X is the figure's left
    let along = Vec3::new(0.0, 1.0, 0.0);
    // flat against the back, the tops outward, so that the barrels are clear of the head; a crossbow's limbs are wide, so that one lies on its belly
    let bow = w == weapon::CROSSBOW;
    let top = if bow { Vec3::new(0.0, 0.0, -1.0) } else { Vec3::new(side, 0.0, 0.0) };
    let half = (end + BUTT) * 0.5 * k;
    let high = MIDDLE.max(LOWEST + half);
    let deep = behind(&ch.outfit) + if bow { 0.075 } else { FLAT };
    let hips = ch.skel.bind_world[0].transform_point(Vec3::ZERO).z;
    let at = Vec3::new(side * ASIDE, high, hips - deep) + along * ((BUTT - end) * 0.5 * k);
    // from where the figure was made to where its spine is
    let moved = bones[SPINE2].mul(&ch.skel.bind_world[SPINE2].inverse_rigid());
    Some((moved.transform_point(at), moved.transform_dir(along).normalized(), moved.transform_dir(top).normalized()))
}

// The guns on the shoulders of `ch`, posed at `model` (Character::pose), for a batch in the renderer's units about its origin.
pub fn on_back(ch: &Character, model: &Mat4, guns: &Guns) -> Vec<(u8, Vec3, Vec3, Vec3, [Option<ItemId>; SLOTS])> {
    let mut out = Vec::new();
    for i in 0..2 {
        if let Some((w, on)) = guns[i] {
            if let Some((at, x, y)) = place(ch, w, i == 1) {
                out.push((w, model.transform_point(at), model.transform_dir(x).normalized(), model.transform_dir(y).normalized(), on));
            }
        }
    }
    out
}

impl Game {
    // After everything has moved: where the guns on the back are in this frame's picture.
    pub(crate) fn sling(&mut self) {
        let seen = self.character_visible();
        let s = match self.survival.as_mut() {
            Some(s) => s,
            None => return,
        };
        s.fight.slung.clear();
        let guns = s.slung();
        if !seen || s.fight.unseen || s.sights.view || (guns[0].is_none() && guns[1].is_none()) {
            return;
        }
        let model = self.ch.pose(self.ch.x, self.ch.y);
        for (w, at, x, y, on) in on_back(&self.ch, &model, &guns) {
            let at = [self.ch.x + (at.x as f64) * 100.0, self.ch.y + (at.z as f64) * 100.0, (at.y as f64) * 100.0];
            s.fight.slung.push(InHand { weapon: w, at: at, forward: x, up: y, on: on });
        }
    }
}

impl crate::survive::Survival {
    // The guns in the two places for long guns, with what is fitted to them.
    pub fn slung(&self) -> Guns {
        let of = |place: u8| {
            let e = self.bag.get(Cell::on(place))?;
            let w = item::def(e.item).weapon;
            Some((w, self.fitted.on(w)))
        };
        [of(SHOULDER), of(SECOND)]
    }
}
