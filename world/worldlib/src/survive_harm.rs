// survive_harm - damage that is no blow of the player's: a falling tree's, and later a fire's, a zombie's or a collapsing house's. It goes
// on to where things break by the player's hand (survive_break.rs, survive_build.rs, survive_fortify.rs), so that they break the same way;
// but the screen says nothing of it and the crosshair shows no mark. Ours, not ZombieGame's.

use survival::breaking;
use survival::camp;
use survival::structure;

use crate::breakwall::WallHit;
use crate::doors::DoorAt;
use crate::housewalk::to_world;
use crate::obstacle::Obstacle;
use crate::survive::{EventKind, Survival};
use crate::world::World;
use crate::wreck::{made_of, PieceHit};

// What is harmed.
pub enum Harmed {
    Wall(WallHit, (f64, f64)), // a piece of a house's wall, and the way it is pushed in (a unit vector in plan)
    Walls(Vec<(WallHit, f64)>, (f64, f64)), // several at once, each with how much of `part` it takes: one crash and a handful of bits for all of them
    Block(usize),              // a cube the player built
    Fort(usize),               // boards over a window, or a patch
    Things(Vec<(Obstacle, u8, f64)>, (f64, f64)), // things of the world: each with what it is made of and its size (breakwall::stuff_of),
    Door(DoorAt),              // a door of an open house,
    Piece(PieceHit, (f64, f64)), // a piece of furniture,
    Prop(u32),                 // and what the player has set up (survive_camp.rs), by its number
}

#[derive(Clone, Copy, PartialEq)]
pub enum By {
    Tree,
    Fire,
    Zombie,
    Car,
}

const BURSTS: usize = 3; // places at which several pieces that go together throw bits,
const BITS: usize = 8; // and so many at each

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
                let (x, y) = if m.cut.along_i { to_world(&h.spec, mid, across) } else { to_world(&h.spec, across, mid) };
                self.hit_wall(world, &m, part, [x, y, (m.cut.z0 + m.cut.z1) * 0.5], way, false);
                !was && world.wall_gone(&m)
            }
            Harmed::Walls(list, way) => self.walls_give(world, &list, way, part),
            Harmed::Block(i) => self.wear_block(world, i, part, false),
            Harmed::Fort(i) => {
                let f = world.doors.forts[i];
                self.wear_fort(world, i, part * structure::strength(f.kind, f.stage), false)
            }
            Harmed::Door(d) => self.door_gives(world, d, part),
            Harmed::Piece(m, way) => match made_of(m.piece.kind) {
                Some((_named, stuff, size)) => {
                    let gone = world.hurt_piece(&m, part) <= 0.0;
                    if gone {
                        self.piece_falls(world, &m, stuff, size, way, false);
                    }
                    gone
                }
                None => false,
            },
            Harmed::Prop(id) => match self.craft.prop(id).map(|p| p.kind) {
                Some(kind) => {
                    self.camp_wear(world, id, part * camp::bears(kind));
                    self.craft.prop(id).is_none()
                }
                None => false,
            },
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
        };
        self.breaking.by = None;
        gave
    }

    fn walls_give(&mut self, world: &mut World, list: &Vec<(WallHit, f64)>, way: (f64, f64), part: f64) -> bool {
        let mut broke: Vec<(u8, [f64; 3], f64)> = Vec::new(); // what it was of, its middle, how wide it was
        for &(m, share) in list.iter() {
            if world.wall_gone(&m) || share * part <= 0.0 || world.hurt_wall(&m, share * part) > 0.0 {
                continue;
            }
            let h = &world.slots[m.slot].open[m.house];
            let mid = (m.cut.lo + m.cut.hi) * 0.5;
            let across = (m.cut.t0 + m.cut.t1) * 0.5;
            let (x, y) = if m.cut.along_i { to_world(&h.spec, mid, across) } else { to_world(&h.spec, across, mid) };
            let (floor, lot) = (h.floor_z(m.cut.floor), (h.spec.lcx, h.spec.lcy));
            // (what holds the house up: it is asked how it stands when all blows of the step have landed)
            if m.cut.floor == 0 && m.cut.side >= 0 && m.stuff != breaking::WINDOW {
                self.collapse.lost(lot.0, lot.1);
            }
            self.leave(world, m.stuff, 1.0, x - way.0 * 24.0, y - way.1 * 24.0, floor);
            broke.push((m.stuff, [x, y, (m.cut.z0 + m.cut.z1) * 0.5], (m.cut.hi - m.cut.lo) * 0.5));
        }
        if broke.is_empty() {
            return false;
        }
        for k in 0..BURSTS.min(broke.len()) {
            let (stuff, at, half) = broke[k * broke.len() / BURSTS.min(broke.len())];
            self.debris.burst(at, way, BITS, half, stuff);
        }
        let first = broke.iter().find(|b| b.0 != breaking::WINDOW).copied().unwrap_or(broke[0]);
        self.gone(first.0, 1.0, first.1);
        self.breaking.broken += (broke.len() - 1) as u32;
        self.forts_fall(world);
        self.foes.forget_ways();
        true
    }

    fn door_gives(&mut self, world: &mut World, d: DoorAt, part: f64) -> bool {
        let (x, y, z) = world.door_place(d);
        if !world.door_breaks(d) || !world.hack_door(d, part) {
            return false;
        }
        self.debris.burst([x, y, z + 32.0], (0.0, 0.0), BITS, 16.0, breaking::DOOR);
        self.breaking.broken += 1;
        self.event(EventKind::DoorBroken, x, y, z, 0.0);
        self.forts_fall(world);
        self.leave(world, breaking::DOOR, 1.0, x, y, z);
        true
    }
}
