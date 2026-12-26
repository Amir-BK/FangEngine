// flightkeys - what the keys and the mouse say in the air in a shared world, as the presses that ride.rs reads (docs/design/vehicles.md, "The
// client"): the stick that the mouse moves and its creeping back are kept here, and a Press has only where it is. Flaps and assist act in the
// step, where their bit goes down.

use fang::host::{Input, KEY_B, KEY_R};
use fang::math::PI;

use crate::flight::Flight;
use crate::game::Game;
use crate::ride::{self, DiveRide};
use crate::skydive;
use crate::walker::{self, Press};

// Two keys against each other, as Press has an axis: nothing is 128.
fn way(more: bool, less: bool) -> u8 {
    if more == less {
        128
    } else if more {
        255
    } else {
        1
    }
}

impl Flight {
    // At the stick. The keys are as keyboard_controls and step_aboard read them.
    pub fn press_of(&mut self, input: &Input, mouse_scale: f32) -> Press {
        let k = self.hands(input, mouse_scale);
        let mut held = ride::notches(k.notches.max(-127).min(127) as i8);
        if k.rudder > 0.0 {
            held |= ride::RUDDER_RIGHT;
        }
        if k.rudder < 0.0 {
            held |= ride::RUDDER_LEFT;
        }
        if k.throttle_up {
            held |= ride::MORE;
        }
        if k.throttle_down {
            held |= ride::LESS;
        }
        if k.space {
            held |= ride::BRAKE;
        }
        if input.keys & KEY_R != 0 {
            held |= ride::FLAPS;
        }
        if input.keys & KEY_B != 0 {
            held |= ride::ASSIST;
        }
        // (up pushes, down pulls)
        Press { ahead: way(input.up(), input.down()), aside: way(input.right(), input.left()), held: held, yaw: ride::turn_of_stick(self.stick.aileron()), pitch: ride::turn_of_stick(self.stick.elevator()) }
    }
}

impl Game {
    // In the air with a parachute, the keys as the game for one reads them (Game::dive_frame). The mouse turns the camera, and that says
    // where one turns to. Space, pressed once, is down in every step until the canopy is out, so that a lost one costs nothing.
    pub(crate) fn dive_keys(&mut self, d: &DiveRide, input: &Input) -> Press {
        let fire = input.fire() && !self.prev_fire;
        let (yaw, tilt) = (self.boom.yaw, self.boom.tilt);
        let mut held = 0;
        if let Some(led) = self.led.as_mut() {
            led.pulls = (led.pulls || fire) && d.state == skydive::FALLS;
            if led.pulls {
                held |= ride::OPEN;
            }
        }
        let ahead = way(input.up(), input.down());
        let aside = way(input.right() || input.key_d() || input.strafe_right(), input.left() || input.key_a() || input.strafe_left());
        // (ride::pull_of takes a quarter turn off the pitch)
        Press { ahead: ahead, aside: aside, held: held, yaw: walker::turn_of(yaw), pitch: walker::turn_of(PI * 0.5 - tilt) }
    }
}
