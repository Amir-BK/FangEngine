// flightshown - the aircraft and the jumpers of a shared world, for the picture, the dials, the ear and the cameras (docs/design/vehicles.md,
// "Aircraft, jumps and parachutes"). Nothing moves here: led.rs has one's own after each input, convoy.rs has the others', and World::fleet_in
// what stands. flight.rs and skydive.rs draw and sound as in the game for one.

use fang::host::Input;

use crate::convoy::Rolling;
use crate::flight::Flight;
use crate::game::Game;
use crate::ride::{DiveRide, Flown};
use crate::skydive::{Diving, Landed};
use crate::world::World;

// One's own aircraft, at the stick: after the last input and one step earlier, how far the picture is from the one to the other, and what is
// left to ease away of a correction (game units, and the heading in radians).
pub struct Stick {
    pub id: u32,
    pub before: Flown,
    pub now: Flown,
    pub part: f64,
    pub off: [f64; 4],
}

// One's own fall, in the same way.
pub struct Fall {
    pub before: DiveRide,
    pub now: DiveRide,
    pub part: f64,
    pub off: [f64; 3],
}

impl Flight {
    // Once a frame in a shared world, after the inputs: what one is in, at the stick or in another place (as the others see it), or neither.
    pub fn show(&mut self, _world: &mut World, stick: Option<&Stick>, seat: Option<(&Rolling, u8)>, _input: &Input, _mouse_scale: f32) {
        self.aboard = stick.is_some() || seat.is_some();
        self.placed = self.aboard;
        self.at_stick = stick.is_some();
        if let Some(s) = stick {
            let body = s.now.body();
            self.rotor = body.rotor;
            self.plane = body.plane;
            self.origin = body.origin;
        }
    }
}

impl Game {
    // Once a frame in a shared world: one's own fall, or none.
    pub(crate) fn show_fall(&mut self, fall: Option<&Fall>, _input: &Input) {
        let f = match fall {
            Some(f) => f,
            None => {
                self.dive = None;
                return;
            }
        };
        let now = f.now.dive();
        self.ch.x = now.x + f.off[0];
        self.ch.y = now.y + f.off[1];
        self.ch.z = now.z + f.off[2];
        self.ch.yaw = now.yaw;
        self.dive = Some(Diving::new(now));
    }

    // One is down: the canopy lies there, and the knees give.
    pub(crate) fn show_landing(&mut self, l: &Landed) {
        self.dive = None;
        self.landed = Some((*l, 0.0));
    }
}
