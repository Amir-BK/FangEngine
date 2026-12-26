// shared - the game in a world shared with others (docs/design/multiplayer.md): the figure goes on foot by the server's step (led.rs), with the keys of
// survival, and nothing is here that the server does not have: no boats and aeroplanes to get into, no editing. E works the door in front, a cupboard,
// a thing in a house or one on the ground: the server is asked, and does it. F gets into a car or onto a bicycle and out of it, which the server does
// too (docs/design/vehicles.md, "Piece one: going ahead"); what one drives goes ahead of the server as the figure does (led.rs).

use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_CTRL, KEY_E};
use fang::math::PI;
use survival::weapon::FISTS;

use crate::bikes::{self, BikeState, Bikes, Saddle};
use crate::cardrive::{self, CarState};
use crate::cars::{self, Cars};
use crate::flight::Flight;
use crate::convoy::{Convoy, Rolling};
use crate::doorways::Seeker;
use crate::fleet::{self, Home, Stand, Standing, BIKE, CAR, ROLLS};
use crate::game::Game;
use crate::ladders;
use crate::led::{Led, Wish};
use crate::mob::Mob;
use crate::obstacle::Obstacle;
use crate::ride::{BELL, BRAKE};
use crate::shelves::{Target, ON_GROUND};
use crate::survive::{Aim, Gait};
use crate::survive_loot::DOOR_FIRST;
use crate::walker::{self, Feet, Press, FACE, SNEAK, SPRINT};
use crate::world::World;

const LEVEL: f32 = crate::character::LEVEL_TILT;
const NEAR_BY: f64 = 300.0; // game units: no vehicle whose middle is farther can be in reach

// The vehicle that F would take.
#[derive(Clone, Copy)]
pub(crate) struct Nearby {
    id: u32, // its record, 0: the seed's own, which `home` names
    home: Home,
    full: bool,   // there is no place free,
    driven: bool, // somebody is at the wheel
}

// The nearest vehicle that the figure may get into from where it is (fleet::reaches): one that stands or lies, or one that somebody sits
// in, as it is drawn.
fn nearest(world: &mut World, feet: &Feet, convoy: &Convoy) -> Option<Nearby> {
    let [x, y, _] = feet.place();
    let mut there: Vec<(u32, Stand)> = Vec::new();
    let mut list: Vec<Standing> = Vec::new();
    // (the chunks that come that near, one to four of them)
    let chunk = |v: f64| (v / 1000.0).floor() as i32;
    for cy in chunk(y - NEAR_BY)..chunk(y + NEAR_BY) + 1 {
        for cx in chunk(x - NEAR_BY)..chunk(x + NEAR_BY) + 1 {
            world.fleet_in(cx, cy, &mut list);
            there.extend(list.iter().map(|s| (s.id, s.stand)));
        }
    }
    for r in convoy.rolling.iter() {
        if let Some(s) = convoy.stand(r.id) {
            there.push((r.id, Stand { how: ROLLS, x: r.x.to_bits(), y: r.y.to_bits(), angle: r.angle.to_bits(), ..*s }));
        }
    }
    let mut near: Vec<Obstacle> = Vec::new();
    let mut best: Option<(f64, Nearby)> = None;
    for (id, s) in there.iter() {
        if s.home.kind != CAR && s.home.kind != BIKE {
            continue;
        }
        let (dx, dy) = (f64::from_bits(s.x) - x, f64::from_bits(s.y) - y);
        let far = (dx * dx + dy * dy).sqrt();
        if far > NEAR_BY || best.map_or(false, |b| b.0 <= far) || !fleet::reaches(world, feet, s, &mut near) {
            continue;
        }
        let seats: &[u16] = if *id == 0 { &[] } else { convoy.seats(*id) };
        let taken = seats.iter().filter(|w| **w != 0).count();
        best = Some((far, Nearby { id: *id, home: s.home, full: taken >= fleet::places(s.home.kind, s.style) as usize, driven: seats.first().map_or(false, |w| *w != 0) }));
    }
    best.map(|b| b.1)
}

// The kind of what one sits in (the record says it; None: no record yet).
fn kind_of(led: &Led, id: u32) -> Option<u8> {
    led.convoy.stand(id).map(|s| s.home.kind)
}

// How fast what one sits in goes, game units a second.
fn speed_of(led: &Led) -> f64 {
    let m = match led.convoy.mine {
        Some(m) => m,
        None => return 0.0,
    };
    if m.place == 0 {
        return match led.ride {
            Some(r) => (fleet::rolls(&r).speed as f64 - 32768.0) / 8.0,
            None => 0.0,
        };
    }
    led.convoy.rolling.iter().find(|r| r.id == m.id).map_or(0.0, |r| r.speed)
}

// Getting out of what one sits in: under which speed, and the prompt's words. None: it is no car and no bicycle (or there is no word of it
// yet), and F and R do nothing.
fn getting_out(kind: Option<u8>) -> Option<(f64, &'static str)> {
    match kind {
        Some(CAR) => Some((cars::EXIT_SPEED, "Get out")),
        Some(BIKE) => Some((bikes::GET_OFF, "Get off")),
        _ => None,
    }
}

// A car of the record's looks, standing where the record has it.
fn parked(world: &World, id: u32, s: &Stand, seats: &[u16]) -> Rolling {
    let (x, y, angle) = (f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle));
    Rolling { id: id, kind: s.home.kind, looks: [s.style, s.look, s.paint], x: x, y: y, z: world.footing(x, y), angle: angle, pitch: 0.0, roll: 0.0, steer: 0.0, speed: 0.0, slows: false, seats: seats.to_vec() }
}

// `busy`: the hands are, in the water or on a ladder.
fn gait(input: &Input, sneaks: bool, busy: bool) -> Gait {
    let aim = input.buttons & BUTTON_RIGHT != 0 && !busy;
    let sneaks = sneaks && !busy;
    Gait { walk: sneaks, sprint: input.thrust() && !sneaks, sneak: sneaks, strafe_keys: false, look: true, inspect: aim, face_camera: aim, halt: false, sights: false }
}

// What the keys say at the wheel of a car or in the saddle: ahead and aside as ride.rs reads them.
fn driving_keys(input: &Input, kind: Option<u8>) -> Press {
    if kind == Some(BIKE) {
        let mut press = bikes::press_of(input, true);
        if input.buttons & BUTTON_LEFT != 0 {
            press.held |= BELL;
        }
        return press;
    }
    let mut press = Press { ahead: 128, aside: 128, held: 0, yaw: 0, pitch: 0 };
    if kind == Some(CAR) {
        if input.up() != input.down() {
            press.ahead = if input.up() { 255 } else { 1 };
        }
        if input.right() != input.left() {
            press.aside = if input.right() { 255 } else { 1 };
        }
        if input.fire() {
            press.held |= BRAKE;
        }
    }
    press
}

impl Game {
    // Before the first frame: the world as every player and the server have it. The figure waits at the landing, unseen, until the server says where it is.
    pub fn enable_shared(&mut self) {
        walker::dress(&mut self.world);
        self.boats = None;
        // (the same keepers as in the game for one, which draw what the server has and move nothing)
        let mut flight = Flight::new();
        flight.shared = true;
        self.flight = Some(flight);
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

    // F: out of what one sits in, or into what the prompt names. The server is asked; where one knows that it would say no, one is told why.
    pub(crate) fn press_ride(&mut self) {
        let led = match self.led.as_mut() {
            Some(l) => l,
            None => return,
        };
        if !led.placed {
            return;
        }
        if let Some(m) = led.convoy.mine {
            if let Some((under, _)) = getting_out(kind_of(led, m.id)) {
                if speed_of(led).abs() < under {
                    led.wishes.push(Wish::Leave);
                } else {
                    led.said.push("Too fast to get out");
                }
            }
        } else if let Some(n) = led.nearby {
            if n.full {
                led.said.push("All seats are taken");
            } else {
                led.wishes.push(Wish::Board { id: n.id, home: n.home, place: 255 });
            }
        }
    }

    // What F and R would do here, key and words, for the screen: nothing, one, or both.
    pub fn ride_prompts(&self) -> Vec<(&'static str, &'static str)> {
        let mut out = Vec::new();
        let led = match &self.led {
            Some(l) if l.placed && !l.bag_open => l,
            _ => return out,
        };
        let m = match led.convoy.mine {
            Some(m) => m,
            None => {
                if let Some(n) = led.nearby.filter(|n| !n.full) {
                    match n.home.kind {
                        BIKE => out.push(("F", "Ride")),
                        CAR => out.push(("F", if n.driven { "Get in" } else { "Drive" })),
                        _ => {}
                    }
                }
                return out;
            }
        };
        let (under, words) = match getting_out(kind_of(led, m.id)) {
            Some(g) => g,
            None => return out,
        };
        if m.place != 0 && led.convoy.seats(m.id).first() == Some(&0) {
            out.push(("R", "Take the wheel"));
        }
        if speed_of(led).abs() < under {
            out.push(("F", words));
        }
        out
    }

    // A frame on foot, or aboard. `sneak_key`: it was pressed just now. Returns how fast the figure, or what it sits in, goes.
    pub(crate) fn walk_shared(&mut self, input: &Input, sneak_key: bool) -> f32 {
        match self.led.as_ref() {
            Some(l) if l.convoy.mine.is_some() => return self.ride_shared(input),
            Some(l) if l.aboard && l.placed => self.got_out(),
            Some(l) if l.aboard => {
                // (out of it, but the server has not said yet where: what one sat in is shown as it was, and the camera stands)
                self.world.step_doors(input.dt as f64);
                return 0.0;
            }
            _ => {}
        }
        self.show_ride(None, None, 0.0, 0.0, input);
        let dt = input.dt;
        let led = match self.led.as_mut() {
            Some(l) => l,
            None => return 0.0,
        };
        // (whoever came off a bicycle gets up: the server has the inputs count for nothing that long)
        if let Some(b) = self.bikes.as_mut() {
            b.down = (b.down - dt).max(0.0);
        }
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
        led.pressed_r = input.key_r();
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
        // (how far the getting up has come, for the picture alone)
        let down = self.bikes.as_ref().map_or(0.0, |b| b.down);
        if down > 0.0 {
            self.ch.rising = Some(1.0 - down / bikes::DOWN);
        } else {
            self.ch.rising = None;
        }
        // (what F would take, as E's below: not with the hands busy)
        led.nearby = if led.placed && !led.bag_open && !self.ch.swimming && !self.ch.climbing && down <= 0.0 { nearest(&mut self.world, &led.feet, &led.convoy) } else { None };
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

    // The keepers draw one's own vehicle, or none, and their chase cameras follow it (each looks after the other's too: only one is there).
    fn show_ride(&mut self, car: Option<&Rolling>, saddle: Option<&Saddle>, pedal: f64, bump: f64, input: &Input) {
        let eye = (self.cam.x, self.cam.y, self.cam.alt, self.cam.yaw);
        if let Some(c) = self.cars.as_mut() {
            c.show(&self.world, car, pedal, bump, eye, input, self.mouse_sens);
        }
        if let Some(b) = self.bikes.as_mut() {
            b.show(&self.world, saddle, eye, input, self.mouse_sens);
        }
    }

    // Out of a seat: the figure where the server has put it, the boom camera behind it, looking as the chase camera did.
    fn got_out(&mut self) {
        let led = match self.led.as_mut() {
            Some(l) => l,
            None => return,
        };
        led.aboard = false;
        led.seen = None;
        let fell = led.came_off;
        led.came_off = false;
        let at = led.shown().at;
        if fell {
            // (while the keeper still has the bicycle: it is heard where it was)
            if let Some(b) = self.bikes.as_mut() {
                b.spill();
            }
        }
        let yaw = self.cam.yaw;
        self.put_figure(at[0], at[1], yaw);
        if fell {
            self.ch.rising = Some(0.0); // seen going down (bikepose.rs); placing the figure cleared it
        }
    }

    // A frame in a seat. The driver's keys go ahead to the vehicle; a passenger's are only answered. One's own vehicle is drawn between its
    // last two steps, a passenger's as the others see it.
    fn ride_shared(&mut self, input: &Input) -> f32 {
        let dt = input.dt;
        let led = match self.led.as_mut() {
            Some(l) => l,
            None => return 0.0,
        };
        let m = match led.convoy.mine {
            Some(m) => m,
            None => return 0.0,
        };
        led.aboard = true;
        led.nearby = None;
        led.door = None;
        led.target = None;
        led.strikes = false;
        led.pressed = input.has(KEY_E);
        let r = input.key_r();
        if r && !led.pressed_r && m.place != 0 && getting_out(kind_of(led, m.id)).is_some() && led.convoy.seats(m.id).first() == Some(&0) {
            if let Some(s) = led.convoy.stand(m.id) {
                let home = s.home;
                led.wishes.push(Wish::Board { id: m.id, home: home, place: 0 });
            }
        }
        led.pressed_r = r;
        let kind = kind_of(led, m.id);
        let mut press = if m.place == 0 { driving_keys(input, kind) } else { driving_keys(input, None) };
        press.yaw = walker::turn_of(self.cam.yaw);
        press.pitch = walker::turn_of(self.cam.pitch + PI * 0.5);
        led.advance(&mut self.world, &mut self.ch, &press, dt);
        let stand = led.convoy.stand(m.id).copied();
        let (mut car, mut saddle, mut pedal) = (None, None, 0.0);
        let bump = led.bump;
        led.bump = 0.0;
        if let Some(s) = stand {
            if s.home.kind == BIKE && m.place == 0 {
                let (was, now, part) = match led.saddle() {
                    Some(b) => b,
                    None => {
                        let stood = BikeState::at(&self.world, f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle));
                        (stood, stood, 1.0)
                    }
                };
                saddle = Some(Saddle { id: m.id, was: was, now: now, part: part, kind: s.style, paint: s.paint });
            } else if s.home.kind == CAR {
                let seen = if m.place == 0 {
                    led.car_shown().map(|r| {
                        let f = f64::from_bits;
                        let throttle = (press.ahead as f64 - 128.0) / 127.0;
                        let handbrake = press.held & BRAKE != 0;
                        let state = CarState { x: f(r.x), y: f(r.y), angle: f(r.angle), speed: f(r.speed), steer: f(r.steer) };
                        // (the handbrake is a brake to the engine too, as in the game for one)
                        pedal = if handbrake { -(state.speed.max(-1.0).min(1.0)) } else { throttle };
                        Rolling { id: m.id, kind: CAR, looks: [s.style, s.look, s.paint], x: state.x, y: state.y, z: f(r.z), angle: state.angle, pitch: f(r.pitch), roll: f(r.roll), steer: state.steer, speed: state.speed, slows: cardrive::braking(&state, throttle, handbrake), seats: Vec::new() }
                    })
                } else {
                    led.convoy.rolling.iter().find(|r| r.id == m.id).cloned()
                };
                // (before the server has said how it goes: as it was last drawn, or as the record has it)
                car = seen.or_else(|| led.seen.clone().filter(|r| r.id == m.id)).or_else(|| Some(parked(&self.world, m.id, &s, led.convoy.seats(m.id))));
            }
        }
        led.seen = car.clone();
        if led.jumped {
            led.jumped = false;
        }
        let speed = speed_of(led);
        self.show_ride(car.as_ref(), saddle.as_ref(), pedal, bump, input);
        let led = match self.led.as_mut() {
            Some(l) => l,
            None => return 0.0,
        };
        if let Some(c) = &car {
            self.ch.x = c.x;
            self.ch.y = c.y;
            self.ch.z = c.z;
        }
        if let Some(p) = self.bikes.as_ref().and_then(|b| b.pedals()) {
            self.ch.ride(p, dt);
        }
        self.ch.speed = 0.0;
        self.cam.x = self.ch.x;
        self.cam.y = self.ch.y;
        self.world.step_doors(dt as f64);
        led.shelves.wait(dt);
        led.shelves.keep(&self.world, self.ch.x, self.ch.y);
        led.shelves.swing(&self.world, dt as f64);
        speed.abs() as f32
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
