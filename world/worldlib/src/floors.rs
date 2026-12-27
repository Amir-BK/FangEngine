// floors - what is under a place: the ground, a roof, a deck, what the player has built, or water. For who falls onto it (skydive.rs) and for what does
// (logs.rs).

use crate::feet::SWIM_IN;
use crate::housewalk::STEP_UP;
use crate::obstacle::{Obstacle, KIND_BOX};
use crate::world::World;

pub const GROUND: u8 = 0;
pub const ROOF: u8 = 1; // a roof, a deck, or what the player has built
pub const WATER: u8 = 2; // too deep to stand in

// The height of the roof of a box at a point: of an open house as one stands on it.
pub(crate) fn roof_of(world: &World, o: &Obstacle, x: f64, y: f64) -> f64 {
    if world.houses && world.opened(o) { world.roof_top(o, x, y) } else { o.roof_at(x, y) }
}

// What is under somebody at (x, y) whose feet are at z: the height and what it is (GROUND, ROOF, WATER). Roofs and decks count from above.
pub fn floor(world: &World, x: f64, y: f64, z: f64, near: &mut Vec<Obstacle>) -> (f64, u8) {
    let mut high = world.footing(x, y);
    let mut on = GROUND;
    let water = world.water(x, y);
    if water - high > SWIM_IN {
        high = water;
        on = WATER;
    }
    if world.collide {
        world.obstacles_near(x, y, 1.0, near);
        for k in 0..near.len() {
            let o = near[k];
            let (mut px, mut py) = (x, y);
            if o.kind == KIND_BOX && o.push_out(&mut px, &mut py, 0.5) {
                let roof = roof_of(world, &o, x, y);
                if roof > high && roof <= z + STEP_UP {
                    high = roof;
                    on = ROOF;
                }
            }
        }
    }
    let built = world.blocks.surface(x, y, z);
    let deck = world.raft_surface(x, y, z);
    for s in [built, deck] {
        if let Some(h) = s {
            if h > high {
                high = h;
                on = ROOF;
            }
        }
    }
    (high, on)
}
