// worldlib::padkeys - what each control of a gamepad does in the world: one table (fang::pad::Bind) for each thing the player can be
// doing. The controls press the keys of the keyboard, so every rule stays where it is. README.md, "Gamepad", has them as a list.
// The tables are functions and not constants: `rattle theorem` takes no constant whose type is another crate's.

use fang::host::*;
use fang::pad::*;

use crate::game::{Game, MOUSE_SENS};

const LOOK: f32 = 3.2; // radians a second with the look stick all the way over
const LOOK_AIMING: f32 = 1.4;
const STICK_REACH: f32 = 0.8; // of the plane's stick, with the pad's all the way over

// In survival, on foot.
fn walk() -> [Bind; 20] {
    [
        key(PAD_START, KEY_ESCAPE),
        key(PAD_STICK_UP, KEY_UP),
        key(PAD_STICK_DOWN, KEY_DOWN),
        key(PAD_STICK_LEFT, KEY_LEFT | KEY_A),
        key(PAD_STICK_RIGHT, KEY_RIGHT | KEY_D),
        latch(PAD_L3, KEY_THRUST),
        key(PAD_R3, KEY_FIRE), // jump, vault, through a window
        mouse(PAD_RT, BUTTON_LEFT),
        mouse(PAD_LT, BUTTON_RIGHT),
        key(PAD_SOUTH, KEY_E),
        key(PAD_WEST, KEY_R),
        key(PAD_EAST, KEY_C),
        key(PAD_NORTH, KEY_F),
        wheel(PAD_LB, -1),
        wheel(PAD_RB, 1),
        key(PAD_UP, KEY_1),
        key(PAD_RIGHT, KEY_2),
        key(PAD_DOWN, KEY_3),
        key(PAD_LEFT, KEY_4),
        key(PAD_BACK, KEY_I),
    ]
}
// The same, dead: A begins again.
fn dead() -> [Bind; 2] {
    [key(PAD_SOUTH, KEY_RESTART), key(PAD_START, KEY_ESCAPE)]
}
// In survival (and in a shared world) with the bag or a container open.
fn bag() -> [Bind; 17] {
    [
        key(PAD_START, KEY_ESCAPE),
        key(PAD_STICK_UP, KEY_UP),
        key(PAD_STICK_DOWN, KEY_DOWN),
        key(PAD_STICK_LEFT, KEY_LEFT),
        key(PAD_STICK_RIGHT, KEY_RIGHT),
        key(PAD_UP, KEY_UP),
        key(PAD_DOWN, KEY_DOWN),
        key(PAD_LEFT, KEY_LEFT),
        key(PAD_RIGHT, KEY_RIGHT),
        key(PAD_SOUTH, KEY_RESTART), // take it, or use it
        key(PAD_WEST, KEY_E),        // take all
        key(PAD_NORTH, KEY_M),       // pick up, put down
        key(PAD_RB, KEY_BRAKE),      // drop
        key(PAD_LB, KEY_R),          // turn what is on its way
        key(PAD_LT, KEY_CTRL),       // (held) half a stack of it
        key(PAD_EAST, KEY_I),        // close
        key(PAD_BACK, KEY_I),
    ]
}
fn car() -> [Bind; 12] {
    [
        key(PAD_START, KEY_ESCAPE),
        key(PAD_RT, KEY_UP),
        key(PAD_LT, KEY_DOWN),
        key(PAD_STICK_LEFT, KEY_LEFT),
        key(PAD_STICK_RIGHT, KEY_RIGHT),
        key(PAD_SOUTH, KEY_FIRE), // the handbrake
        key(PAD_NORTH, KEY_F),
        key(PAD_WEST, KEY_T), // in survival: the radio
        key(PAD_UP, KEY_1), // in survival: eat and drink
        key(PAD_RIGHT, KEY_2),
        key(PAD_DOWN, KEY_3),
        key(PAD_LEFT, KEY_4),
    ]
}
// On a bicycle: the stick or the right trigger pedals, its press pedals hard.
fn bike() -> [Bind; 16] {
    [
        key(PAD_START, KEY_ESCAPE),
        key(PAD_STICK_UP, KEY_UP),
        key(PAD_STICK_DOWN, KEY_DOWN),
        key(PAD_RT, KEY_UP),
        key(PAD_LT, KEY_DOWN),
        key(PAD_STICK_LEFT, KEY_LEFT),
        key(PAD_STICK_RIGHT, KEY_RIGHT),
        latch(PAD_L3, KEY_THRUST),
        key(PAD_NORTH, KEY_F),
        key(PAD_SOUTH, KEY_E), // standing: use
        mouse(PAD_RB, BUTTON_LEFT), // the bell
        key(PAD_BACK, KEY_I),
        key(PAD_UP, KEY_1), // in survival: eat and drink
        key(PAD_RIGHT, KEY_2),
        key(PAD_DOWN, KEY_3),
        key(PAD_LEFT, KEY_4),
    ]
}
// The plane or the helicopter: its stick follows the left one (Hands::fly).
fn air() -> [Bind; 14] {
    [
        key(PAD_START, KEY_ESCAPE),
        key(PAD_RT, KEY_THRUST), // power; a helicopter: up
        key(PAD_LT, KEY_CTRL),
        key(PAD_LB, KEY_Q), // the rudder
        key(PAD_RB, KEY_E),
        key(PAD_SOUTH, KEY_FIRE), // the wheel brakes
        key(PAD_WEST, KEY_R),     // the flaps
        key(PAD_EAST, KEY_B),     // the assist
        key(PAD_NORTH, KEY_F),
        key(PAD_R3, KEY_V), // the view
        key(PAD_UP, KEY_1), // in survival: eat and drink
        key(PAD_RIGHT, KEY_2),
        key(PAD_DOWN, KEY_3),
        key(PAD_LEFT, KEY_4),
    ]
}
// The world without survival, on foot and as the free camera.
fn roam() -> [Bind; 9] {
    [
        key(PAD_START, KEY_ESCAPE),
        key(PAD_STICK_UP, KEY_UP),
        key(PAD_STICK_DOWN, KEY_DOWN),
        key(PAD_STICK_LEFT, KEY_LEFT | KEY_A),
        key(PAD_STICK_RIGHT, KEY_RIGHT | KEY_D),
        key(PAD_SOUTH, KEY_FIRE), // run; the camera: fast
        latch(PAD_L3, KEY_FIRE),
        key(PAD_NORTH, KEY_F),
        key(PAD_BACK, KEY_C), // figure or free camera
    ]
}
fn fly() -> [Bind; 9] {
    [
        key(PAD_START, KEY_ESCAPE),
        key(PAD_STICK_UP, KEY_UP),
        key(PAD_STICK_DOWN, KEY_DOWN),
        key(PAD_STICK_LEFT, KEY_LEFT | KEY_A),
        key(PAD_STICK_RIGHT, KEY_RIGHT | KEY_D),
        key(PAD_SOUTH, KEY_FIRE),
        key(PAD_RT, KEY_THRUST), // up
        key(PAD_LT, KEY_BRAKE),  // down
        key(PAD_BACK, KEY_C),
    ]
}

// The settings menu and the launcher (worldvk's menu.rs): B goes back to the game, and does nothing in the launcher, where Escape quits.
fn menu() -> [Bind; 12] {
    [
        key(PAD_STICK_UP, KEY_UP),
        key(PAD_STICK_DOWN, KEY_DOWN),
        key(PAD_STICK_LEFT, KEY_LEFT),
        key(PAD_STICK_RIGHT, KEY_RIGHT),
        key(PAD_UP, KEY_UP),
        key(PAD_DOWN, KEY_DOWN),
        key(PAD_LEFT, KEY_LEFT),
        key(PAD_RIGHT, KEY_RIGHT),
        key(PAD_SOUTH, KEY_RESTART),
        key(PAD_RB, KEY_TAB), // the next page
        key(PAD_EAST, KEY_ESCAPE),
        key(PAD_START, KEY_ESCAPE),
    ]
}

const HELD: f32 = 0.5; // seconds B is held to lie down (arms)

// What the pad holds from one frame to the next.
pub struct Hands {
    keys: PadKeys,
    flying: bool, // the plane's stick is where the pad put it
    b: f32,       // arms: how long B has been held on foot; negative: it has done its lying down
    was: u32,     // the buttons that were down
    taken: u32,   // of LB, RB and A: pressed while one aims where one can lean, so until it is let go it does not what walk() says
}

impl Hands {
    pub fn new() -> Hands {
        Hands { keys: PadKeys::new(), flying: false, b: 0.0, was: 0, taken: 0 }
    }

    // The frame's keys, buttons, wheel and mouse motion of the pad, for what the player is doing now.
    pub fn step(&mut self, pad: &Pad, game: &Game, dt: f32) -> Added {
        let b = self.b;
        self.b = 0.0;
        let pressed = pad.buttons & !self.was;
        self.was = pad.buttons;
        self.taken &= pad.buttons;
        // the look is mouse motion, and a pixel of that turns by mouse_sens
        let look = LOOK / game.mouse_sens.max(1e-5);
        if let Some(s) = &game.survival {
            if s.dead {
                return self.keys.step(pad, 1, &dead(), look, dt);
            }
            if s.ui_open() {
                return self.keys.step(pad, 2, &bag(), 0.0, dt);
            }
        }
        if let Some(l) = &game.led {
            if l.bag_open {
                return self.keys.step(pad, 2, &bag(), 0.0, dt);
            }
            if game.riding() {
                return self.keys.step(pad, 10, &bike(), look, dt);
            }
            // (who sits beside the driver keeps the keys of walking: R, for a free wheel, is among them)
            if (game.driving() || game.boating()) && l.convoy.mine.map_or(false, |m| m.place == 0) {
                return self.keys.step(pad, 5, &car(), look, dt);
            }
            return self.keys.step(pad, 6, &walk(), look, dt);
        }
        if game.aboard() {
            let mut a = self.keys.step(pad, 4, &air(), 0.0, dt);
            self.fly(pad, game, &mut a);
            return a;
        }
        self.flying = false;
        if game.riding() {
            return self.keys.step(pad, 10, &bike(), look, dt);
        }
        // falling or under the canopy: the stick is W A S D and A is space, which opens the parachute
        if game.dive.is_some() || game.carried().is_some() {
            return self.keys.step(pad, 7, &roam(), look, dt);
        }
        if game.driving() || game.boating() {
            return self.keys.step(pad, 5, &car(), look, dt);
        }
        if let Some(s) = &game.survival {
            let look = if s.player.aiming { look * LOOK_AIMING / LOOK } else { look };
            // aiming, LB and RB lean out as Q and E do (through a scope they magnify), and A, which is E, rests. Not a table of its own: a
            // change of tables lets go of every button, the trigger that aims too
            if s.leans_by_e() {
                self.taken |= pressed & if s.sights.scoped() { PAD_SOUTH } else { PAD_LB | PAD_RB | PAD_SOUTH };
            }
            let mut rest = *pad;
            rest.buttons &= !self.taken;
            let mut a = self.keys.step(&rest, 6, &walk(), look, dt);
            if self.taken & PAD_LB != 0 {
                a.keys |= KEY_Q;
            }
            if self.taken & PAD_RB != 0 {
                a.keys |= KEY_E;
            }
            if s.arms {
                self.lie(&mut a, b, dt);
            }
            return a;
        }
        if game.char_mode {
            return self.keys.step(pad, 7, &roam(), look, dt);
        }
        self.keys.step(pad, 8, &fly(), look, dt)
    }

    // B with arms: tapped it is C as ever, on letting go; held for half a second it is Z, lie down.
    fn lie(&mut self, a: &mut Added, was: f32, dt: f32) {
        let held = a.keys & KEY_C != 0;
        a.keys &= !KEY_C;
        if !held {
            if was > 0.0 {
                a.keys |= KEY_C;
            }
        } else if was < 0.0 {
            self.b = was;
        } else if was + dt >= HELD {
            a.keys |= KEY_Z;
            self.b = -1.0;
        } else {
            self.b = was + dt;
        }
    }

    // The keys of the pad while a menu is open.
    pub fn menu(&mut self, pad: &Pad, launcher: bool, dt: f32) -> Added {
        let mut a = self.keys.step(pad, 9, &menu(), 0.0, dt);
        if launcher {
            a.keys &= !KEY_ESCAPE;
        }
        a
    }

    // The mouse pushes the plane's stick (VirtualStick::feed), so the motion that brings it to where the pad's stick is makes the pad an
    // analog one. A pad that is let alone leaves the stick to the mouse, after one last motion back to the middle.
    fn fly(&mut self, pad: &Pad, game: &Game, a: &mut Added) {
        let held = pad.lx != 0.0 || pad.ly != 0.0;
        if !held && !self.flying {
            return;
        }
        self.flying = held;
        if let Some(f) = &game.flight {
            let pixels = 90.0 * MOUSE_SENS / game.mouse_sens.max(1e-5); // the motion for the whole way
            // gentle near the middle; pulling the pad's stick back pulls the plane's
            let far = (pad.lx * pad.lx + pad.ly * pad.ly).sqrt().min(1.0) * STICK_REACH;
            a.dx = ((pad.lx * far - f.stick.x) * pixels).round() as i32;
            a.dy = ((-pad.ly * far - f.stick.y) * pixels).round() as i32;
        }
    }
}
