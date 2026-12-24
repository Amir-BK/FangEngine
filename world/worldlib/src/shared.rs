// shared - the game in a world shared with others (docs/design/multiplayer.md): the figure goes on foot by the server's step (led.rs), with the keys of
// survival, and nothing is here that the server does not have: no cars, boats and aeroplanes to get into, no editing. E works the door in front: the server is asked, and does it.

use fang::host::{Input, BUTTON_RIGHT, KEY_CTRL, KEY_E};
use fang::math::PI;

use crate::doorways::Seeker;
use crate::game::Game;
use crate::led::Led;
use crate::survive::Gait;
use crate::walker::{self, Press, FACE, SNEAK, SPRINT};

const LEVEL: f32 = crate::character::LEVEL_TILT;

fn gait(input: &Input, sneaks: bool, swims: bool) -> Gait {
    let aim = input.buttons & BUTTON_RIGHT != 0 && !swims;
    let sneaks = sneaks && !swims;
    Gait { walk: sneaks, sprint: input.thrust() && !sneaks, sneak: sneaks, strafe_keys: false, look: true, inspect: aim, face_camera: aim, halt: false }
}

impl Game {
    // Before the first frame: the world as every player and the server have it. The figure waits at the landing, unseen, until the server says where it is.
    pub fn enable_shared(&mut self) {
        walker::dress(&mut self.world);
        self.flight = None;
        self.boats = None;
        self.cars = None;
        self.traffic = None;
        self.editor.sealed = true;
        self.char_mode = true;
        let mut led = Led::new();
        led.stamp = walker::stamp(&mut self.world);
        self.led = Some(led);
        let (x, y) = walker::landing(&self.world);
        self.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 3, 0);
        self.ch.place(x, y, 0.0);
        self.ch.ground(&self.world);
        self.cam.x = x;
        self.cam.y = y;
        self.boom.tilt = LEVEL;
        self.snap = true;
    }

    // Is the figure somewhere yet?
    pub fn placed(&self) -> bool {
        match &self.led {
            Some(l) => l.placed,
            None => true,
        }
    }

    // A frame on foot. `sneak_key`: it was pressed just now. Returns how fast the figure goes.
    pub(crate) fn walk_shared(&mut self, input: &Input, sneak_key: bool) -> f32 {
        let dt = input.dt;
        let led = match self.led.as_mut() {
            Some(l) => l,
            None => return 0.0,
        };
        if sneak_key {
            led.sneaks = !led.sneaks;
        }
        let g = gait(input, led.sneaks || input.has(KEY_CTRL), self.ch.swimming);
        let (dx, dy) = (input.mouse_dx(), input.mouse_dy());
        let free = input.alt();
        if dx != 0 || dy != 0 {
            let (dyaw, dtilt) = (-(dx as f32) * self.mouse_sens, (dy as f32) * self.mouse_sens);
            if free {
                self.boom.free_look(dyaw, dtilt);
            } else {
                self.boom.look(dyaw, dtilt);
            }
        }
        if !free {
            self.boom.free_return(dt);
        }
        // (the keys' three ways of each axis as Press has them: nothing is 128)
        let mut press = Press { ahead: 128, aside: 128, held: 0, yaw: walker::turn_of(self.boom.yaw), pitch: walker::turn_of(self.boom.tilt + PI * 0.5) };
        if input.up() != input.down() {
            press.ahead = if input.up() { 255 } else { 1 };
        }
        if input.key_d() != input.key_a() {
            press.aside = if input.key_d() { 255 } else { 1 };
        }
        if g.sprint {
            press.held |= SPRINT;
        }
        if g.sneak {
            press.held |= SNEAK;
        }
        if g.face_camera {
            press.held |= FACE;
        }
        let mut turn = 0.0f32;
        if input.left() && !input.key_a() {
            turn += 1.0;
        }
        if input.right() && !input.key_d() {
            turn -= 1.0;
        }
        led.advance(&mut self.world, &mut self.ch, &press, dt);
        if led.placed {
            let s = led.shown();
            if led.jumped {
                led.jumped = false;
                self.snap = true;
                let c = led.feet.chunk();
                self.world.stream(c[0], c[1], 1, 0);
            }
            self.ch.show_as(&s, &self.world);
        }
        led.door = None;
        if led.placed && !self.ch.swimming {
            let who = Seeker { x: self.ch.x, y: self.ch.y, z: self.ch.z, gaze: self.boom.yaw, yaw: self.ch.yaw, struck: None };
            if let Some(u) = who.find(&self.world, 1.0e12, &mut self.obs_scratch) {
                led.door = Some((self.world.door_name(u.at), u.open));
            }
        }
        let e = input.has(KEY_E);
        if e && !led.pressed {
            if let Some((name, open)) = led.door {
                led.works.push((name, !open));
            }
        }
        led.pressed = e;
        self.world.step_doors(dt as f64);
        self.ch.animate(dt);
        self.ch.float(&self.world, self.seconds, dt);
        self.ch.settle(&self.world, dt);
        let v = self.boom.update(&self.world, &self.ch, turn, g.inspect, dt, self.snap, &mut self.obs_scratch);
        self.cam.x = v.x;
        self.cam.y = v.y;
        self.cam.alt = v.alt;
        self.cam.yaw = v.yaw;
        self.cam.pitch = v.pitch;
        self.ch.speed
    }
}
