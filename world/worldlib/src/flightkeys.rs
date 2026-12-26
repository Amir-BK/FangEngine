// flightkeys - what the keys and the mouse say in the air in a shared world, as the presses that ride.rs reads (docs/design/vehicles.md, "The
// client"): the stick that the mouse moves and its creeping back are kept here, and a Press has only where it is.

use fang::host::Input;

use crate::flight::Flight;
use crate::fleetair;
use crate::game::Game;
use crate::ride::DiveRide;
use crate::walker::Press;

impl Flight {
    // At the stick.
    pub fn press_of(&mut self, _input: &Input, _mouse_scale: f32) -> Press {
        fleetair::still_flying()
    }
}

impl Game {
    // In the air with a parachute; the mouse turns the camera, and that says where one turns to.
    pub(crate) fn dive_keys(&mut self, d: &DiveRide, _input: &Input) -> Press {
        fleetair::still_diving(d)
    }
}
