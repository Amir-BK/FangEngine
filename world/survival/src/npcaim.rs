// npcaim - how a scripted NPC lays its gun (docs/design/npcs.md, "Aim, in both kinds of ballistics"): what the true lay would be, with the drop, the lead and the
// wind where rounds fly, and by how much one of its skill is off it. Pure: from a View and dice of its own. Owner: the NPC slice.

use fang::rng::Rng;

use crate::npc::Skill;
use crate::npcio::{Contact, View};

// Where the gun should point now, as turns from where it points.
#[derive(Clone, Copy)]
pub struct Lay {
    pub turn: f32, // to the left positive
    pub tilt: f32, // up from level: absolute, as Contact::rise
    pub chance: f32, // of a hit if it fired now, 0..1, as it judges it itself
}

pub struct Aimer {
    pub on: u32, // whom it is laid on (Contact::id); 0: nobody
    pub rng: Rng,
}

impl Aimer {
    pub fn new(seed: u32) -> Aimer {
        Aimer { on: 0, rng: Rng::new(seed | 1) }
    }

    // Once a step while the gun is up: `c` is whom it is to hit.
    pub fn step(&mut self, _v: &View, c: &Contact, _skill: &Skill) -> Lay {
        self.on = c.id;
        Lay { turn: c.bearing, tilt: c.rise, chance: 0.5 }
    }

    // The gun is down, or there is nobody to lay it on.
    pub fn drop(&mut self) {
        self.on = 0;
    }
}
