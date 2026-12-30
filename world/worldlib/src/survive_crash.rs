// survive_crash - what comes of a car that has run into something, in survival for one: the things that it hit break the way whatever else breaks
// things does it (survive_harm.rs), the walls that it broke in its own step fall (crashing.rs), and the driver is hurt.

use survival::camp;
use survival::crash;
use survival::needs::End;

use crate::cars::{Cars, Ripe};
use crate::crashing::{Knock, Target};
use crate::survive::{Blow, EventKind, Survival};
use crate::survive_harm::{By, Harmed};
use crate::survive_npcs::PLAYER;
use crate::world::World;

const TANK: f64 = 20.0; // how high in a car its tank is

impl Survival {
    // The crafted things that a car could run into, with their kinds and what is left of them.
    pub(crate) fn car_crafted(&self, out: &mut Vec<(u32, u8, f64)>) {
        out.clear();
        for p in self.craft.props.iter() {
            if crash::crafted(p.kind).is_some() {
                out.push((p.id, p.kind, p.hp / camp::bears(p.kind)));
            }
        }
    }

    // The driver is hurt by the car they sit in: stopping too fast, or burning. Its shelter is from bites, and counts for nothing here.
    pub(crate) fn car_hurts(&mut self, what: Blow, damage: f64, at: (f64, f64, f64), felt: bool) {
        if self.dead || damage <= 0.0 {
            return;
        }
        if !self.needs.dead() {
            self.blow = what;
        }
        self.lying = false;
        self.needs.hurt(damage);
        if self.needs.dead() {
            self.needs.end = End::Killed;
        }
        if felt {
            self.event(EventKind::Hurt, at.0, at.1, at.2, damage);
        }
    }

    // What has happened to the cars in this frame, and to whoever sits in one.
    pub(crate) fn car_step(&mut self, world: &mut World, cars: &Cars, dt: f64) {
        if let Some(d) = cars.driven {
            let at = (d.state.x, d.state.y, d.z);
            let burns = d.cond.dead;
            if burns >= crash::CATCHES && burns < crash::BURNS {
                if burns - dt < crash::CATCHES {
                    self.event(EventKind::CarBurns, at.0, at.1, at.2, 0.0);
                }
                // (it is felt once a second, not sixty times)
                let felt = burns.floor() > (burns - dt).floor();
                self.car_hurts(Blow::Fire, crash::SCORCHES * dt, at, false);
                self.ignite_player(3.0);
                if felt && !self.dead {
                    self.event(EventKind::Hurt, at.0, at.1, at.2, crash::SCORCHES);
                }
            }
            self.car_hurts(Blow::Crash, cars.hurt, at, true);
        }
        for o in cars.met.iter() {
            self.pump_struck(world, o, PLAYER);
        }
        for e in cars.dies.iter() {
            self.event(EventKind::CarDies, e.0, e.1, e.2, if e.3 { 1.0 } else { 0.0 });
        }
        self.crash_step(world, cars);
    }

    // Cars that have burned long enough go up, where the mode has that, and are black shells from then on. Who still sits in one does not live.
    pub(crate) fn tanks_go_up(&mut self, world: &mut World, cars: &mut Cars) {
        if cars.ripe.is_empty() {
            return;
        }
        let ripe: Vec<Ripe> = cars.ripe.drain(..).collect();
        if !self.mode.tanks {
            return;
        }
        for r in ripe.iter() {
            let at = match cars.driven {
                Some(d) if r.driven => [d.state.x, d.state.y, d.z],
                _ => r.at,
            };
            cars.goes_up(world, r);
            self.tank_goes_up(world, [at[0], at[1], at[2] + TANK], r.by);
            if r.driven && cars.driven.is_some() {
                self.car_hurts(Blow::Blast, 1000.0, (at[0], at[1], at[2]), true);
            }
        }
    }

    // What the car did in its step (cars.struck): the things are broken, and the walls it has broken fall. Walls last, for what hangs on
    // them falls with them, and forts from the last to the first, so that the numbers of the others stay.
    fn crash_step(&mut self, world: &mut World, cars: &Cars) {
        self.knocked(world, &cars.struck);
    }

    pub(crate) fn knocked(&mut self, world: &mut World, struck: &Vec<Knock>) {
        if struck.is_empty() {
            return;
        }
        let rank = |k: &Knock| match k.what {
            Target::Fort(i) => 1000000 + i,
            Target::Block(i) => 2000000 + i,
            Target::Wall(_) => 0,
            _ => 3000000,
        };
        let mut list = struck.clone();
        list.sort_by(|a, b| rank(b).cmp(&rank(a)));
        // (a piece of a house may bring down others, so each is looked up again by where it stood)
        let places: Vec<[f64; 3]> = world.blocks.list.iter().map(|b| [b.x, b.y, b.z]).collect();
        for k in list.iter() {
            match k.what {
                Target::Door(d) => {
                    self.harm(world, Harmed::Door(d, k.way), k.part, By::Car);
                }
                Target::Fort(i) => {
                    self.harm(world, Harmed::Fort(i), k.part.min(1.0), By::Car);
                }
                Target::Block(i) => {
                    let p = places[i];
                    if let Some(i) = world.blocks.list.iter().position(|b| b.x == p[0] && b.y == p[1] && b.z == p[2]) {
                        self.harm(world, Harmed::Block(i), k.part, By::Car);
                    }
                }
                Target::Piece(m) => {
                    self.harm(world, Harmed::Piece(m, k.way), k.part, By::Car);
                }
                Target::Crafted(id) => {
                    self.harm(world, Harmed::Crafted(id), k.part, By::Car);
                }
                Target::Wall(m) => {
                    self.breaking.by = Some(By::Car);
                    if k.left > 0.0 {
                        self.debris.burst(k.at, k.way, 2, 4.0, m.stuff);
                    } else {
                        self.wall_gave(world, &m, k.way);
                    }
                    self.breaking.by = None;
                }
            }
        }
    }
}
