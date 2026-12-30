// swarm - the dead as one sees them from the air (docs/design/airlift.md): a great many, each no more than a place, a heading and a pace. Nobody is ever near one, so they do not
// bite, die or think: they wander about their home, go towards the loudest thing they hear, and stand against the walls that stop them. Drawn as instances of shared poses
// (worldvk's swarmdraw.rs). Units: game units (1 m = 100/3), seconds.

use crate::digest::Mix;
use crate::world::World;

// Where some of them live: `many` of them within `r` of the place.
#[derive(Clone, Copy)]
pub struct Home {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub many: u32,
}

// A colony's wall: a square along the axes, `half` to each side of its middle. None of them is ever inside.
#[derive(Clone, Copy)]
pub struct Wall {
    pub x: f64,
    pub y: f64,
    pub half: f64,
}

// Something to be heard: at that place with loudness 1, and not at all from `reach` on. They go to the loudest.
#[derive(Clone, Copy)]
pub struct Noise {
    pub x: f64,
    pub y: f64,
    pub reach: f64,
    pub loud: f64,
}

// One to be drawn.
#[derive(Clone, Copy)]
pub struct Seen {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,  // looks along (-sin yaw, -cos yaw), as onslaught::Figure
    pub pace: f32, // game units a second
    pub phase: f32, // of its step, 0..1
    pub look: u32, // any number: its looks go by it
}

pub struct Swarm {
    pub homes: Vec<Home>,
    pub walls: Vec<Wall>,
    pub seen: Vec<Seen>, // who is about, near enough to the eye to be there at all
}

impl Swarm {
    pub fn new(_seed: u32, homes: Vec<Home>, walls: Vec<Wall>) -> Swarm {
        Swarm { homes: homes, walls: walls, seen: Vec::new() }
    }

    // One frame. `eye`: the helicopter; who lives far from it need not be there.
    pub fn step(&mut self, _world: &World, _dt: f64, _eye: [f64; 3], _noises: &[Noise]) {}

    // How many are within `r` of a place.
    pub fn count(&self, x: f64, y: f64, r: f64) -> usize {
        self.seen.iter().filter(|s| (s.x - x) * (s.x - x) + (s.y - y) * (s.y - y) < r * r).count()
    }

    // How many stand right against a wall (by its number), 0 while it is too far from the eye.
    pub fn pressing(&self, _wall: usize) -> usize {
        0
    }

    pub(crate) fn mix(&self, m: &mut Mix) {
        m.int(self.seen.len() as i64);
    }
}
