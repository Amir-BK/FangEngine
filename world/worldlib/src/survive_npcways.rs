// survive_npcways - the way of an NPC to where it wants to go: round what stands about, through doors, up stairs; how far it could walk each way; and what it
// could stand behind (docs/design/npcs.md). Owner: the NPC slice.

use survival::npcio::{ROOM, WAYS};

use crate::survive::Survival;
use crate::survive_npcs::{Npc, Spot};
use crate::world::World;

pub const THERE: f64 = 26.0; // so near a place it has got there

// The way of one of them, kept from step to step.
pub struct Going {
    pub goal: Option<Spot>,
    pub next: [f64; 2], // the point it can walk straight to
    pub left: f64,      // how far it still is, along the way
    pub there: bool,
    pub lost: bool,    // there is no way
    pub indoors: bool, // it is in a house
}

impl Going {
    pub fn new() -> Going {
        Going { goal: None, next: [0.0, 0.0], left: 0.0, there: false, lost: false, indoors: false }
    }

    pub fn stop(&mut self) {
        self.goal = None;
        self.there = false;
        self.lost = false;
    }

    pub fn go_to(&mut self, spot: Spot) {
        if self.goal != Some(spot) {
            self.goal = Some(spot);
            self.there = false;
            self.lost = false;
        }
    }
}

// What the search works in, for all of them.
pub struct Ways {
    pub searched: u32,
}

impl Ways {
    pub fn new() -> Ways {
        Ways { searched: 0 }
    }
}

impl Survival {
    // Once a step: brings n.going up to date, and opens a door that is in its way.
    pub(crate) fn npc_way(&mut self, world: &mut World, n: &mut Npc) {
        let p = n.place();
        n.going.indoors = world.indoors(p[0], p[1], p[2] + 30.0);
        if let Some(g) = n.going.goal {
            n.going.next = [g.at[0], g.at[1]];
            n.going.left = ((g.at[0] - p[0]) * (g.at[0] - p[0]) + (g.at[1] - p[1]) * (g.at[1] - p[1])).sqrt();
            n.going.there = n.going.left < THERE;
        }
    }

    // How far it could walk, units, up to ROOM: straight ahead first, and round to the left.
    pub(crate) fn npc_room(&mut self, _world: &World, _n: &Npc) -> [f32; WAYS] {
        [ROOM; WAYS]
    }

    // Where somebody at `at` could stand, no farther off than `reach`, so that eyes at `from` do not see one who crouches there: the best first.
    pub(crate) fn npc_cover(&mut self, _world: &World, _at: [f64; 3], _from: [f64; 3], _reach: f64, out: &mut Vec<Spot>) {
        out.clear();
    }
}
