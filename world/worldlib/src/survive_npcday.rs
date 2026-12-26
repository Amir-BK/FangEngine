// survive_npcday - an NPC's day when nobody is after it: what there is to take, search, look through and board up near by, the work itself, eating and dressing
// wounds, and what it leaves when it dies (docs/design/npcs.md). Owner: the NPC slice.

use survival::npcio::Controls;

use crate::survive::Survival;
use crate::survive_npcs::{Npc, Spot};
use crate::world::World;

pub struct Day {
    pub work: f64, // seconds what it is doing still takes: it stands still meanwhile
}

impl Day {
    pub fn new() -> Day {
        Day { work: 0.0 }
    }

    pub fn busy(&self) -> bool {
        self.work > 0.0
    }
}

impl Survival {
    // Adds what it could do near by (npcio's THING, BODY, HOUSE, OPENING, POST) to `out`. Asked about once in a second.
    pub(crate) fn npc_errands(&mut self, _world: &World, _n: &mut Npc, _out: &mut Vec<Spot>) {}

    // Once a step: `act` at the place it has got to, and a bandage or a meal from its bag.
    pub(crate) fn npc_work(&mut self, _world: &mut World, _n: &mut Npc, _c: &Controls) {}

    // It has just died: what it carried can be found on it.
    pub(crate) fn npc_leaves(&mut self, _n: &mut Npc) {}
}
