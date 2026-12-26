// survive_collapse - what a house that gives way does in survival (docs/design/destruction.md, "Houses"): it groans while it still stands and cracks when too
// little of it holds. Which house it is and where its rubble lies: ruins.rs; the numbers: survival::collapse; where its pieces go: survive_break.rs. A world
// in which no house loses a piece is as it was. Ours, not ZombieGame's.

use survival::breaking;
use survival::collapse;

use crate::housewalk::HouseWalk;
use crate::ruins;
use crate::survive::{EventKind, Survival};
use crate::town;
use crate::world::World;

// What survival keeps of the houses that give way.
pub struct Collapses {
    asked: Vec<(f64, f64)>,        // the lots of the houses that lost a piece of the ground floor's outer wall in this step,
    groaned: Vec<(f64, f64, f64)>, // of those that have groaned the lot, and when it was last heard (Survival::seconds),
    pub first: Option<(f64, f64)>, // and the middle of one that groans for the first time in this step
}

impl Collapses {
    pub fn new() -> Collapses {
        Collapses { asked: Vec::new(), groaned: Vec::new(), first: None }
    }

    // A piece that helps to hold up the house of this lot has gone.
    pub(crate) fn lost(&mut self, lot_x: f64, lot_y: f64) {
        if !self.asked.iter().any(|a| a.0 == lot_x && a.1 == lot_y) {
            self.asked.push((lot_x, lot_y));
        }
    }
}

// The open house of this lot.
fn open_house(world: &World, lot_x: f64, lot_y: f64) -> Option<&HouseWalk> {
    for s in world.slots.iter() {
        if !s.live {
            continue;
        }
        for h in s.open.iter() {
            if h.spec.lcx == lot_x && h.spec.lcy == lot_y {
                return Some(h);
            }
        }
    }
    None
}

impl Survival {
    // Once a step, when all blows have landed: each house that lost a piece is asked once how it stands. (One that cracks cannot be saved.)
    pub fn collapse_ask(&mut self, world: &mut World) {
        self.collapse.first = None;
        if self.collapse.asked.is_empty() {
            return;
        }
        let asked = std::mem::replace(&mut self.collapse.asked, Vec::new());
        for (lx, ly) in asked {
            if world.ruins.cracks.iter().any(|c| c.spec.lcx == lx && c.spec.lcy == ly) {
                continue;
            }
            let (spec, held) = match open_house(world, lx, ly) {
                Some(h) => (h.spec, h.held(&world.doors)),
                None => continue,
            };
            let stuff = match ruins::stuff_of(&spec) {
                Some(k) => k,
                None => continue,
            };
            let how = collapse::state(&held);
            if how == collapse::FIRM {
                continue;
            }
            let (x, y) = town::house_centre(&spec);
            let z = spec.base;
            let high = spec.top() - spec.base;
            let amount = if stuff == breaking::SIDING { -high } else { high };
            // (in a world that takes no more changes it goes on standing, and groans)
            if how == collapse::GIVES_WAY && world.crack(&spec, collapse::CRACKS) {
                self.event(EventKind::HouseCracks, x, y, z, amount);
                self.foes.noise(x, y, z, collapse::GROAN_HEARD);
                continue;
            }
            match self.collapse.groaned.iter().position(|g| g.0 == lx && g.1 == ly) {
                Some(i) => {
                    if self.seconds - self.collapse.groaned[i].2 < collapse::GROAN_AGAIN {
                        continue;
                    }
                    self.collapse.groaned[i].2 = self.seconds;
                }
                None => {
                    self.collapse.groaned.push((lx, ly, self.seconds));
                    self.collapse.first = Some((x, y));
                }
            }
            self.event(EventKind::HouseGroans, x, y, z, amount);
            self.foes.noise(x, y, z, collapse::GROAN_HEARD);
        }
    }
}
