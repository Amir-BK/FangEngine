// survive_peek - Q and E lean out to the left and the right (peek.rs) in the modes that have it (Mode::leans), beside what these keys do anyway:
// aiming, both lean and do nothing else; not aiming, E uses what the screen offers and leans where it offers nothing, and Q tapped is the torch
// still. The rest of the step is not told of a key that leans.

use fang::host::{Input, BUTTON_RIGHT, KEY_E, KEY_Q};

use crate::survive::Survival;

const TAP: f64 = 0.2; // seconds: Q let go within this, by one who does not aim, is a tap

pub struct Leaning {
    prev: u64,
    left: bool, // Q leans until it is let go,
    right: bool, // and E
    held: f64,   // seconds Q has been held
    taps: bool,  // it may still be a tap
    pub(crate) air: bool, // in a jump or over something
}

impl Leaning {
    pub fn new() -> Leaning {
        Leaning { prev: 0, left: false, right: false, held: 0.0, taps: false, air: false }
    }
}

impl Survival {
    // On one's feet, with nothing else to do with the body? (Not in the aeroplane, falling or under the canopy: there the keys are what they are elsewhere.)
    fn may_lean(&self) -> bool {
        let p = &self.player;
        self.mode.leans && !self.leaning.air && !self.diving && !self.dead && p.on_foot && !p.swimming && !p.climbing && !self.lying && !self.lie_between && !self.ui_open() && !self.building.on && self.hide.is_none() && self.leap.is_none()
    }

    // Does the player aim, over the shoulder or down the sights? Then E is no use key here (the screen does not offer it).
    pub fn leans_by_e(&self) -> bool {
        self.player.aiming && self.may_lean()
    }

    // Would E do something here?
    fn offered(&self) -> bool {
        self.use_prompt().is_some() || self.leap_at.is_some() || self.blaze.douse.is_some() || self.loot.search.is_some()
    }

    // First in a step: which of the two keys lean, and the input without them.
    pub(crate) fn lean_keys(&mut self, input: &Input, dt: f64) -> Input {
        let mut rest = *input;
        if !self.mode.leans {
            return rest;
        }
        let new = input.keys & !self.leaning.prev;
        self.leaning.prev = input.keys;
        let may = self.may_lean();
        let aims = may && (input.buttons & BUTTON_RIGHT != 0 || self.sights.up);
        if new & KEY_E != 0 {
            self.leaning.right = may && (aims || !self.offered());
        }
        if new & KEY_Q != 0 {
            self.leaning.left = may;
            self.leaning.held = 0.0;
            self.leaning.taps = may;
        }
        let l = &mut self.leaning;
        if l.right {
            rest.keys &= !KEY_E;
            l.right = input.keys & KEY_E != 0;
        }
        if l.left {
            l.held += dt;
            l.taps = l.taps && !aims && l.held <= TAP;
            rest.keys &= !KEY_Q;
            if input.keys & KEY_Q == 0 {
                l.left = false;
                if l.taps {
                    rest.keys |= KEY_Q; // (for this one step: the torch)
                }
            }
        }
        rest
    }

    // Where the player wants to lean: -1 left, 1 right. Who runs does not.
    pub(crate) fn lean_wanted(&self, input: &Input, sprint: bool) -> f32 {
        if !self.may_lean() || (sprint && self.player.moving) {
            return 0.0;
        }
        let right = self.leaning.right && input.keys & KEY_E != 0;
        let left = self.leaning.left && input.keys & KEY_Q != 0;
        right as i32 as f32 - left as i32 as f32
    }
}
