// splinters - what is seen and heard of a fence, a post, a lamp or a small tree that a car knocks down in a shared world (docs/design/vehicles.md,
// "Through fences"): the planks and the falling trunk of the game for one (survive_debris.rs) and a crack. One's own at once, when one's game goes
// ahead through it; another's when the server says so. The picture of the chunk without it comes a little later (World::fell).

use fang::math::{cos, sin};
use survival::breaking;

use crate::breakwall::stuff_of;
use crate::cardrive::CarState;
use crate::convoy::Convoy;
use crate::felled::Thing;
use crate::fleet::{Ride, CAR};
use crate::obstacle::Obstacle;
use crate::survive_debris::Debris;
use crate::world::World;

const SHOWN_WITHIN: f64 = 3300.0; // game units (100 m) from the figure
const OWN_KEPT: usize = 32; // that the server has not spoken of yet
const NEAR_IT: f64 = 250.0; // whose car it was: one so near that moves

// A crack at a place.
#[derive(Clone, Copy)]
pub struct Crack {
    pub at: [f64; 3],
    pub stuff: u8, // survival::breaking
}

pub struct Splinters {
    pub debris: Debris,
    pub cracks: Vec<Crack>, // to be heard; whoever plays them empties it
    own: Vec<Thing>,
}

impl Splinters {
    pub fn new() -> Splinters {
        Splinters { debris: Debris::new(0x51f), cracks: Vec::new(), own: Vec::new() }
    }

    pub fn forget(&mut self) {
        self.own.clear();
        self.cracks.clear();
    }

    fn breaks(&mut self, world: &mut World, o: &Obstacle, way: (f64, f64), speed: f64) {
        let stuff = match stuff_of(o) {
            Some(s) => s.0,
            None => return,
        };
        world.thrown(o, way.0, way.1);
        let grown = if stuff == breaking::TREE { world.grown_at(o.x, o.y) } else { None };
        let ground = self.debris.topples(world, o, stuff, way, speed, grown);
        self.cracks.push(Crack { at: [o.x, o.y, ground], stuff: stuff });
    }

    // A car, one's own or another's, is here now: the wild bushes under it go flat. That is this game's picture alone: they stop nobody, so
    // the server knows nothing of them, and the drive is the same with them.
    pub fn rolls_over(&mut self, world: &mut World, car: &CarState) {
        let on = if car.speed < 0.0 { -1.0 } else { 1.0 };
        let way = (cos(car.angle as f32) as f64 * on, sin(car.angle as f32) as f64 * on);
        let list = world.car_flattens(car);
        for b in list.iter() {
            self.debris.rustles(world, b, way, car.speed.abs());
        }
        if let Some(b) = list.first() {
            self.cracks.push(Crack { at: [b.x, b.y, b.z], stuff: breaking::LEAVES });
        }
    }

    // One's own car has gone through these in an input taken for the first time.
    pub fn went_through(&mut self, world: &mut World, broke: &[Obstacle], ride: &Ride) {
        let r = match ride {
            Ride::Car(r) => r,
            _ => return,
        };
        let (a, v) = (f64::from_bits(r.angle) as f32, f64::from_bits(r.speed));
        let s = if v < 0.0 { -1.0 } else { 1.0 };
        for o in broke {
            let t = Thing::of(o);
            if self.own.contains(&t) {
                continue;
            }
            if self.own.len() >= OWN_KEPT {
                self.own.remove(0);
            }
            self.own.push(t);
            self.breaks(world, o, (cos(a) as f64 * s, sin(a) as f64 * s), v.abs());
        }
    }

    // The server says that a thing is broken in this moment; the world still has it. `feet`: where one is.
    pub fn told(&mut self, world: &mut World, t: &Thing, convoy: &Convoy, feet: (f64, f64)) {
        if let Some(k) = self.own.iter().position(|o| o == t) {
            self.own.remove(k);
            return;
        }
        let (x, y) = t.at();
        if (x - feet.0).hypot(y - feet.1) > SHOWN_WITHIN {
            return;
        }
        let o = match world.standing(t) {
            Some(o) => o,
            None => return,
        };
        // away from the nearest car that moves; one that only leaned on it, or that is not told of, throws it nowhere
        let mut best = NEAR_IT;
        let mut car: Option<CarState> = None;
        for r in convoy.rolling.iter().filter(|r| r.kind == CAR) {
            let d = (r.x - x).hypot(r.y - y);
            if d < best {
                best = d;
                car = Some(CarState { speed: r.speed, ..CarState::at(r.x, r.y, r.angle) });
            }
        }
        let (way, speed) = match car {
            Some(c) => {
                let s = if c.speed < 0.0 { -1.0 } else { 1.0 };
                ((cos(c.angle as f32) as f64 * s, sin(c.angle as f32) as f64 * s), c.speed.abs())
            }
            None => ((1.0, 0.0), 0.0),
        };
        self.breaks(world, &o, way, speed);
    }
}

