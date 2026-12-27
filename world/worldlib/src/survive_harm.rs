// survive_harm - damage that is no blow of the player's: a falling tree's or a car's, and later a fire's, a zombie's or a collapsing house's. It goes
// on to where things break by the player's hand (survive_break.rs, survive_build.rs, survive_fortify.rs), so that they break the same way;
// but the screen says nothing of it and the crosshair shows no mark. Ours, not ZombieGame's.

use survival::breaking;
use survival::structure;

use crate::breakwall::WallHit;
use crate::doors::DoorAt;
use crate::obstacle::Obstacle;
use crate::survive::Survival;
use crate::world::World;
use crate::wreck::PieceHit;

// What is harmed.
pub enum Harmed {
    Wall(WallHit, (f64, f64)), // a piece of a house's wall, and the way it is pushed in (a unit vector in plan)
    Block(usize),              // a cube the player built
    Fort(usize),               // boards over a window, or a patch
    Things(Vec<(Obstacle, u8, f64)>, (f64, f64)), // things of the world: each with what it is made of and its size (breakwall::stuff_of),
    Door(DoorAt, (f64, f64)), // a door with its bar,
    Piece(PieceHit, (f64, f64)), // a piece of furniture,
    Crafted(u32),             // and something crafted that stands, by its number: of it `part` is of what it bears whole
}

#[derive(Clone, Copy, PartialEq)]
pub enum By {
    Tree,
    Fire,
    Zombie,
    Car,
    Blast,
}

impl Survival {
    // Takes `part` of its full strength off what is harmed. True if something gave way.
    pub fn harm(&mut self, world: &mut World, what: Harmed, part: f64, by: By) -> bool {
        if part <= 0.0 {
            return false;
        }
        self.breaking.by = Some(by);
        let gave = match what {
            Harmed::Wall(m, way) => {
                let was = world.wall_gone(&m);
                let h = &world.slots[m.slot].open[m.house];
                let mid = (m.cut.lo + m.cut.hi) * 0.5;
                let across = (m.cut.t0 + m.cut.t1) * 0.5;
                let (x, y) = if m.cut.along_i { crate::housewalk::to_world(&h.spec, mid, across) } else { crate::housewalk::to_world(&h.spec, across, mid) };
                self.hit_wall(world, &m, part, [x, y, (m.cut.z0 + m.cut.z1) * 0.5], way, false);
                !was && world.wall_gone(&m)
            }
            Harmed::Block(i) => self.wear_block(world, i, part, false),
            Harmed::Fort(i) => {
                let f = world.doors.forts[i];
                self.wear_fort(world, i, part * structure::strength(f.kind, f.stage), false)
            }
            Harmed::Things(list, way) => {
                let mut used: Vec<(Obstacle, u8, f64)> = Vec::new();
                let mut fell = false;
                for (o, stuff, size) in list.iter() {
                    let at = [o.x, o.y, o.top];
                    let (left, up) = self.wear_thing(world, o, *stuff, part, at, way);
                    if left > 0.0 {
                        continue;
                    }
                    if *stuff == breaking::TREE {
                        fell = self.fells(world, o, way, up) || fell;
                    } else {
                        used.push((*o, *stuff, *size));
                    }
                }
                (!used.is_empty() && self.things_give(world, &used, way)) || fell
            }
            Harmed::Door(d, way) => self.wear_door(world, d, part, way),
            Harmed::Piece(m, way) => self.wear_piece(world, &m, part, way),
            Harmed::Crafted(id) => match self.craft.props.iter().find(|p| p.id == id).map(|p| p.kind) {
                Some(kind) => {
                    self.camp_wear(world, id, part * survival::camp::bears(kind));
                    !self.craft.props.iter().any(|p| p.id == id)
                }
                None => false,
            },
        };
        self.breaking.by = None;
        gave
    }
}
