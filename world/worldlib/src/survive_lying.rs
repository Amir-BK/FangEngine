// survive_lying - lying down as the rules have it (docs/design/arms.md, "Lying down"): Z lies down and gets up, C gets up to a crouch, Space
// stands; what gets one up by itself; where there is no lying down; and what of the other keys a lying player has not. How the figure looks
// and crawls: lying.rs. Nothing here does anything without Survival::arms. Owner: the fight slice.

use fang::host::{Input, BUTTON_LEFT, KEY_C, KEY_FIRE, KEY_Z};
use survival::weapon;

use crate::character::Character;
use crate::lying;
use crate::survive::{Player, Survival};
use crate::world::World;

const WET: f64 = 8.0; // no lying in water deeper than this
pub const TOLD: f64 = 2.5; // seconds the screen says why not

// Why one cannot lie down here (0: one can).
pub const NO_ROOM: u8 = 1;
pub const TOO_STEEP: u8 = 2;
pub const TOO_WET: u8 = 3;
pub const NOT_NOW: u8 = 4;

impl Player {
    // A height in the world that is `standing` while the player is up, and `lying` over the ground under the head when flat.
    pub fn lowered(&self, standing: f64, lying: f64) -> f64 {
        if self.low <= 0.0 {
            return standing;
        }
        standing + (self.z + lying + self.rise - standing) * self.low
    }
}

impl Survival {
    fn no_lying(&mut self, world: &World, ch: &Character) -> u8 {
        if ch.drop > 0.0 || ch.rising().is_some() || ch.airborne() || ch.vaulting() {
            NOT_NOW // (in the air, vaulting, or still getting up after coming off a bicycle)
        } else if ch.swimming || world.water(ch.x, ch.y) - ch.z > WET {
            TOO_WET
        } else if lying::too_steep(world, ch.x, ch.y, ch.z, ch.yaw) {
            TOO_STEEP
        } else if !lying::room(world, ch.x, ch.y, ch.z, ch.yaw, &mut self.scratch) {
            NO_ROOM
        } else {
            0
        }
    }

    // Once a step, before the other keys are answered: `pressed` and `clicked` of this step. Answers the keys the others still see.
    pub(crate) fn lie_step(&mut self, input: &Input, pressed: u64, clicked: u8, world: &World, ch: &mut Character, busy: bool, dt: f64) -> u64 {
        let mut pressed = pressed;
        self.lie_told = (self.lie_told - dt).max(0.0);
        if input.buttons & BUTTON_LEFT == 0 {
            self.lie_click = false;
        }
        if !self.arms {
            return pressed;
        }
        // a car, a ladder, a wardrobe, a window: at once on the feet
        let away = !self.player.on_foot || self.hide.is_some() || self.leap.is_some() || ch.climbing;
        if away {
            self.lying = false;
            ch.stand_up_now();
        }
        if self.dead {
            // who dies lying stays as he lies
            self.lying = false;
            ch.lie.grip.dead = ch.prone > 0.0;
        } else {
            if self.lying && (ch.swimming || ch.drop > 0.0 || self.building.on || world.water(ch.x, ch.y) - ch.z > WET) {
                self.lying = false;
            }
            if !away && !busy && !self.ui_open() && !self.building.on {
                if pressed & KEY_Z != 0 {
                    if self.lying {
                        self.lying = false;
                    } else {
                        let why = self.no_lying(world, ch);
                        if why == 0 {
                            self.lying = true;
                            self.sneaking = false;
                        } else {
                            self.lie_no = why;
                            self.lie_told = TOLD;
                        }
                    }
                } else if self.lying && pressed & KEY_C != 0 {
                    self.lying = false;
                    self.sneaking = true;
                    pressed &= !KEY_C;
                } else if self.lying && pressed & KEY_FIRE != 0 {
                    self.lying = false;
                }
                // a click with what is no gun gets one up, and does nothing else
                if (self.lying || ch.prone > 0.0) && clicked & BUTTON_LEFT != 0 && !weapon::def(self.weapon()).gun {
                    self.lying = false;
                    self.lie_click = true;
                }
            }
        }
        ch.lie.down = self.lying;
        self.lie_between = ch.prone > 0.0 && !(self.lying && ch.prone >= 1.0);
        // hidden and quiet as one who lies only once flat: on the way down and up one is as one stands
        self.player.lying = ch.prone >= 1.0;
        self.player.low = ch.lain() as f64;
        self.player.rise = ch.lie.head_rise;
        pressed
    }
}
