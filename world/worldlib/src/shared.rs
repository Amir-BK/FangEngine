// shared - the game in a world shared with others (docs/design/multiplayer.md): the figure goes on foot by the server's step (led.rs), with the keys of
// survival, and nothing is here that the server does not have: no boats and aeroplanes to get into, no editing. E works the door in front, a cupboard,
// a thing in a house or one on the ground: the server is asked, and does it.

use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_CTRL, KEY_E};
use fang::math::PI;
use survival::weapon::FISTS;

use crate::bikes::Bikes;
use crate::cars::Cars;
use crate::doorways::Seeker;
use crate::game::Game;
use crate::ladders;
use crate::led::{Led, Wish};
use crate::mob::Mob;
use crate::shelves::{Target, ON_GROUND};
use crate::survive::{Aim, Gait};
use crate::survive_loot::DOOR_FIRST;
use crate::walker::{self, Press, FACE, SNEAK, SPRINT};

const LEVEL: f32 = crate::character::LEVEL_TILT;

// `busy`: the hands are, in the water or on a ladder.
fn gait(input: &Input, sneaks: bool, busy: bool) -> Gait {
    let aim = input.buttons & BUTTON_RIGHT != 0 && !busy;
    let sneaks = sneaks && !busy;
    Gait { walk: sneaks, sprint: input.thrust() && !sneaks, sneak: sneaks, strafe_keys: false, look: true, inspect: aim, face_camera: aim, halt: false, sights: false }
}

impl Game {
    // Before the first frame: the world as every player and the server have it. The figure waits at the landing, unseen, until the server says where it is.
    pub fn enable_shared(&mut self) {
        walker::dress(&mut self.world);
        self.flight = None;
        self.boats = None;
        // (the same keepers as in the game for one, which draw what the server has and move nothing)
        let mut cars = Cars::new();
        cars.shared = true;
        self.cars = Some(cars);
        let mut bikes = Bikes::new();
        bikes.shared = true;
        self.bikes = Some(bikes);
        self.traffic = None;
        self.editor.sealed = true;
        self.char_mode = true;
        let mut led = Led::new();
        let stamp = walker::stamp(&mut self.world);
        led.stamp = walker::sign(stamp, walker::rules(&self.world));
        self.led = Some(led);
        self.mob = Some(Mob::new());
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
        let g = gait(input, led.sneaks || input.has(KEY_CTRL), self.ch.swimming || self.ch.climbing);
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
        if input.buttons & BUTTON_LEFT != 0 && !self.ch.swimming && !self.ch.climbing && !led.bag_open {
            led.strikes = true;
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
            if self.ch.climbing {
                if let Some(h) = &self.ch.rungs {
                    self.boom.yaw = ladders::keep_off(self.boom.yaw, h, dt);
                }
            }
        }
        self.world.step_doors(dt as f64);
        if led.placed {
            led.shelves.wait(dt);
            led.shelves.keep(&self.world, self.ch.x, self.ch.y);
            led.shelves.swing(&self.world, dt as f64);
        } else {
            self.ch.speed = 0.0;
        }
        self.ch.motion.arms_at(FISTS, led.blows.swung, led.blows.swings, 10.0);
        self.ch.animate(dt);
        self.ch.float(&self.world, self.seconds, dt);
        self.ch.settle(&self.world, dt);
        let v = self.boom.update(&self.world, &self.ch, turn, g.inspect, dt, self.snap, &mut self.obs_scratch);
        self.cam.x = v.x;
        self.cam.y = v.y;
        self.cam.alt = v.alt;
        self.cam.yaw = v.yaw;
        self.cam.pitch = v.pitch;
        self.hands(input.has(KEY_E));
        self.ch.speed
    }
    // What E would do here, as in the game for one (survive_loot.rs, loot_step); `e`: it is down.
    fn hands(&mut self, e: bool) {
        let led = match self.led.as_mut() {
            Some(l) => l,
            None => return,
        };
        led.door = None;
        led.target = None;
        if led.placed && !self.ch.swimming && !self.ch.climbing && !led.bag_open {
            let who = Seeker { x: self.ch.x, y: self.ch.y, z: self.ch.z, gaze: self.boom.yaw, yaw: self.ch.yaw, struck: None };
            let aim = Aim::from_eye(&self.cam);
            let mut things: Vec<(Target, f64)> = Vec::new();
            led.shelves.near_things(&who, &mut things);
            let (target, score) = led.shelves.find_target(&self.world, &who, &aim, &things, &Vec::new(), &mut self.obs_scratch);
            led.target = target;
            let best = if score < 0.0 { score } else { score + DOOR_FIRST };
            if let Some(u) = who.find(&self.world, best, &mut self.obs_scratch) {
                led.door = Some((self.world.door_name(u.at), u.open));
            }
        }
        if e && !led.pressed {
            if let Some((name, open)) = led.door {
                led.wishes.push(Wish::Door { name: name, open: !open });
            } else if let Some(t) = led.target {
                if t.key.what == ON_GROUND {
                    led.wishes.push(Wish::Pick { id: t.key.n as u32, to: None });
                } else if let Some((lot_x, lot_y, id, want)) = led.shelves.wish(&t) {
                    led.wishes.push(Wish::Take { lot_x: lot_x, lot_y: lot_y, id: id, want: want });
                }
            }
        }
        led.pressed = e;
    }
}
