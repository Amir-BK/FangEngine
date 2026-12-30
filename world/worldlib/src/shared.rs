// shared - the game in a world shared with others (docs/design/multiplayer.md): the figure goes on foot by the server's step (led.rs), with the keys of
// survival, and nothing is here that the server does not have: no editing. E works the door in front, a cupboard,
// a thing in a house or one on the ground: the server is asked, and does it. F gets into a car or onto a bicycle and out of it, which the server does
// too (docs/design/vehicles.md, "Piece one: going ahead"); what one drives goes ahead of the server as the figure does (led.rs). Aircraft are
// the same ("Aircraft, jumps and parachutes"): F gets in and out, held in the air it jumps, and one who has jumped falls ahead of the server
// too. What is seen of an aircraft and a fall is flightshown.rs. Boats and the ferry are got into as cars are, on foot and swimming, and what one
// rows or steers goes ahead like a car; what is seen of them is boatshown.rs.

use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_CTRL, KEY_E};
use fang::math::PI;
use flightlib::helicopter;
use flightlib::model::{self, VirtualStick};
use survival::weapon::FISTS;

use crate::bikes::{self, BikeState, Bikes, Saddle};
use crate::boats::{self, BoatState, Boats};
use crate::boatshown::{self, Aboard, Own};
use crate::cardrive::{self, CarState};
use crate::cars::{self, Cars};
use crate::character::Boom;
use crate::flight::{self, Flight, GU};
use crate::flightshown;
use crate::convoy::{Convoy, Mine, Rolling};
use crate::doorways::Seeker;
use crate::fleet::{self, Home, Stand, Standing, BIKE, BOAT, CAR, HELICOPTER, ROLLS, STANDS};
use crate::fleetair;
use crate::fleetboat;
use crate::game::{Game, MOUSE_SENS};
use crate::ladders;
use crate::led::{Led, Wish};
use crate::mob::Mob;
use crate::obstacle::Obstacle;
use crate::ride::{BELL, BRAKE, FLAPS};
use crate::shelves::{Target, ON_GROUND};
use crate::survive::{Aim, Gait};
use crate::survive_loot::DOOR_FIRST;
use crate::walker::{self, Feet, Press, FACE, SNEAK, SPRINT};
use crate::world::World;

const LEVEL: f32 = crate::character::LEVEL_TILT;
const NEAR_BY: f64 = 500.0; // game units: no vehicle whose middle is farther can be in reach (a corner of the ferry is farthest out)

// The vehicle that F would take.
#[derive(Clone, Copy)]
pub(crate) struct Nearby {
    id: u32, // its record, 0: the seed's own, which `home` names
    home: Home,
    style: u8,
    full: bool,   // there is no place free,
    driven: bool, // somebody is at the wheel
}

// How high over the ground an aircraft that the others see is, metres over where it rests (reckoned: who sits at the stick knows better).
fn height_of(world: &World, r: &Rolling) -> f32 {
    let rest = if r.kind == HELICOPTER { helicopter::SKID } else { model::rest_pose().1 };
    ((r.z - world.footing(r.x, r.y)) / GU) as f32 - rest
}

// The nearest vehicle that the figure may get into from where it is (fleet::reaches): one that stands or lies, or one that somebody sits
// in, as it is drawn. Who swims (`swims`) is offered boats alone; between a boat and another, the boat unless the other is as near or nearer, as in
// the game for one (Game::boat_in_reach), a boat going by the distance to its outline.
fn nearest(world: &mut World, feet: &Feet, convoy: &Convoy, swims: bool) -> Option<Nearby> {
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
        // (one that flies overhead is not one to get into, though reaches looks at the ground plan alone)
        if fleetair::is_aircraft(r.kind) && height_of(world, r) > flight::JUMP_AGL {
            continue;
        }
        if let Some(s) = convoy.stand(r.id) {
            there.push((r.id, Stand { how: ROLLS, x: r.x.to_bits(), y: r.y.to_bits(), angle: r.angle.to_bits(), ..*s }));
        }
    }
    let mut near: Vec<Obstacle> = Vec::new();
    let mut best: Option<(f64, Nearby)> = None;
    let mut boat: Option<(f64, Nearby)> = None;
    for (id, s) in there.iter() {
        let floats = s.home.kind == BOAT;
        if !floats && (swims || (s.home.kind != CAR && s.home.kind != BIKE && !fleetair::is_aircraft(s.home.kind))) {
            continue;
        }
        let (sx, sy, angle) = (f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle));
        let (dx, dy) = (sx - x, sy - y);
        let far = if floats { boats::outline_distance(s.style, sx, sy, angle, x, y) } else { (dx * dx + dy * dy).sqrt() };
        let than = if floats { &boat } else { &best };
        if (dx * dx + dy * dy).sqrt() > NEAR_BY || than.map_or(false, |b| b.0 <= far) || !fleet::reaches(world, feet, s, &mut near) {
            continue;
        }
        let seats: &[u16] = if *id == 0 { &[] } else { convoy.seats(*id) };
        let taken = seats.iter().filter(|w| **w != 0).count();
        let found = Some((far, Nearby { id: *id, home: s.home, style: s.style, full: taken >= fleet::places(s.home.kind, s.style) as usize, driven: seats.first().map_or(false, |w| *w != 0) }));
        if floats {
            boat = found;
        } else {
            best = found;
        }
    }
    let other = best.map(|(far, n)| {
        let near_as = match there.iter().find(|s| s.1.home == n.home && s.0 == n.id) {
            Some((_, s)) if s.home.kind == CAR => cars::in_reach_of(&CarState::at(f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle)), x, y).unwrap_or(far),
            Some((_, s)) if s.home.kind == BIKE => bikes::outline(f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle), x, y),
            _ => far,
        };
        (near_as, n)
    });
    match (boat, other) {
        (Some(b), Some(o)) => Some(if o.0 <= b.0 { o.1 } else { b.1 }),
        (b, o) => b.or(o).map(|n| n.1),
    }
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
            // (a boat goes sideways too, and the server's rule for getting out goes by that)
            Some(fleet::Ride::Boat(b)) => boatshown::speed_of(&b),
            Some(r) => (fleet::rolls(&r).speed as f64 - 32768.0) / 8.0,
            None => 0.0,
        };
    }
    led.convoy.rolling.iter().find(|r| r.id == m.id).map_or(0.0, |r| r.speed)
}

// A passenger in an aircraft that rolls and of which no report is at hand (just after a new line, or with the reports late): whether it is up
// is not known, so F is neither offered nor taken.
fn unseen(led: &Led, m: Mine) -> bool {
    m.place != 0 && led.convoy.stand(m.id).map_or(false, |s| s.in_use()) && !led.convoy.rolling.iter().any(|r| r.id == m.id)
}

// Getting out of what one sits in: under which speed, and the prompt's words. None: it is no car, bicycle or boat (or there is no word of it
// yet), and F and R do nothing.
fn getting_out(kind: Option<u8>) -> Option<(f64, &'static str)> {
    match kind {
        Some(CAR) => Some((cars::EXIT_SPEED, "Get out")),
        Some(BIKE) => Some((bikes::GET_OFF, "Get off")),
        Some(BOAT) => Some((boats::EXIT_SPEED, "Get out")),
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
    Gait { walk: sneaks, sprint: input.thrust() && !sneaks, sneak: sneaks, strafe_keys: false, look: true, inspect: aim, face_camera: aim, halt: false, sights: false, lean: 0.0 }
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
    if kind == Some(CAR) || kind == Some(BOAT) {
        if input.up() != input.down() {
            press.ahead = if input.up() { 255 } else { 1 };
        }
        if input.right() != input.left() {
            press.aside = if input.right() { 255 } else { 1 };
        }
        if input.fire() && kind == Some(CAR) {
            press.held |= BRAKE;
        }
    }
    press
}

impl Game {
    // Before the first frame: the world as every player and the server have it. The figure waits at the landing, unseen, until the server says where it is.
    pub fn enable_shared(&mut self) {
        walker::dress(&mut self.world);
        self.boats = Some(Boats::shared());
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
            if kind_of(led, m.id).map_or(false, fleetair::is_aircraft) {
                if unseen(led, m) {
                    return;
                }
                let slow = speed_of(led).abs() / GU * 3.6 < flight::LEAVE_KMH as f64;
                if self.flies() {
                    // (held: aircraft_shared counts it)
                    if let Some(f) = self.flight.as_mut() {
                        f.jump = 0.0;
                    }
                } else if let Some(l) = self.led.as_mut() {
                    if slow {
                        l.wishes.push(Wish::Leave);
                    } else {
                        l.said.push("Too fast to get out");
                    }
                }
            } else if let Some((under, _)) = getting_out(kind_of(led, m.id)) {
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
                        k if fleetair::is_aircraft(k) => out.push(("F", if n.driven { "Get in" } else { "Board" })),
                        BOAT => out.push(("F", if n.driven { "Get in" } else { boatshown::board_words(n.style) })),
                        _ => {}
                    }
                }
                return out;
            }
        };
        if kind_of(led, m.id).map_or(false, fleetair::is_aircraft) {
            if m.place != 0 && led.convoy.seats(m.id).first() == Some(&0) {
                out.push(("R", "Take the stick"));
            }
            if unseen(led, m) {
            } else if self.flies() {
                out.push(("F", "Jump"));
            } else if speed_of(led).abs() / GU * 3.6 < flight::LEAVE_KMH as f64 {
                out.push(("F", "Get out"));
            }
            return out;
        }
        let (under, words) = match getting_out(kind_of(led, m.id)) {
            Some(g) => g,
            None => return out,
        };
        if m.place != 0 && led.convoy.seats(m.id).first() == Some(&0) {
            let boat = led.convoy.stand(m.id).filter(|s| s.home.kind == BOAT).map(|s| s.style);
            out.push(("R", boat.map_or("Take the wheel", boatshown::wheel_words)));
        }
        if speed_of(led).abs() < under {
            out.push(("F", words));
        }
        out
    }

    // Is what one sits in up in the air, so that F is for jumping? At the stick the aircraft says; a passenger's is reckoned from where the
    // others see it.
    fn flies(&self) -> bool {
        let led = match &self.led {
            Some(l) => l,
            None => return false,
        };
        let m = match led.convoy.mine {
            Some(m) => m,
            None => return false,
        };
        if m.place == 0 {
            return self.flight.as_ref().map_or(false, |f| f.at_stick && f.airborne());
        }
        led.up
    }

    // A frame on foot, aboard or in the air. `sneak_key`: it was pressed just now. Returns how fast the figure, or what it is in, goes.
    pub(crate) fn walk_shared(&mut self, input: &Input, sneak_key: bool) -> f32 {
        match self.led.as_ref() {
            Some(l) if l.convoy.mine.is_some() => return self.ride_shared(input),
            Some(l) if l.in_air() => return self.fall_shared(input),
            Some(l) if l.aboard && l.placed => self.got_out(),
            Some(l) if l.aboard => {
                // (out of it, but the server has not said yet where: what one sat in is shown as it was, and the camera stands)
                self.world.step_doors(input.dt as f64);
                return 0.0;
            }
            _ => {}
        }
        self.show_ride(None, None, None, 0.0, 0.0, input);
        self.show_sky(input);
        // (the server may have had one down before it was so here)
        self.come_down();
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
        // (what F would take, as E's below: not with the hands busy; who swims may get into a boat)
        led.nearby = if led.placed && !led.bag_open && !self.ch.climbing && down <= 0.0 { nearest(&mut self.world, &led.feet, &led.convoy, self.ch.swimming) } else { None };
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
    fn show_ride(&mut self, car: Option<&Rolling>, saddle: Option<&Saddle>, boat: Option<&Own>, pedal: f64, bump: f64, input: &Input) {
        let eye = (self.cam.x, self.cam.y, self.cam.alt, self.cam.yaw);
        if let Some(b) = self.boats.as_mut() {
            b.show(&self.world, boat, eye, input, self.mouse_sens, self.seconds);
        }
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
        let first = !led.aboard;
        led.aboard = true;
        led.nearby = None;
        led.door = None;
        led.target = None;
        led.strikes = false;
        led.pressed = input.has(KEY_E);
        let r = input.key_r();
        let kind = kind_of(led, m.id);
        let air = kind.map_or(false, fleetair::is_aircraft);
        led.took = led.took && r;
        if r && !led.pressed_r && m.place != 0 && (air || getting_out(kind).is_some()) && led.convoy.seats(m.id).first() == Some(&0) {
            if let Some(s) = led.convoy.stand(m.id) {
                let home = s.home;
                led.wishes.push(Wish::Board { id: m.id, home: home, place: 0 });
                led.took = true;
            }
        }
        led.pressed_r = r;
        if air {
            return self.aircraft_shared(input, m);
        }
        let mut press = if m.place == 0 { driving_keys(input, kind) } else { driving_keys(input, None) };
        press.yaw = walker::turn_of(self.cam.yaw);
        press.pitch = walker::turn_of(self.cam.pitch + PI * 0.5);
        led.advance(&mut self.world, &mut self.ch, &press, dt);
        let stand = led.convoy.stand(m.id).copied();
        let (mut car, mut saddle, mut pedal) = (None, None, 0.0);
        let mut boat: Option<Own> = None;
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
            } else if s.home.kind == BOAT {
                // (at the wheel as led.rs has it; beside it as the others see it, and where it lies when nobody is)
                let told = if m.place == 0 {
                    led.boat_shown().map(|r| (fleetboat::state_of(&r), true))
                } else {
                    led.convoy.rolling.iter().find(|r| r.id == m.id).map(|r| (boatshown::state_told(r), false))
                };
                let lies = if s.how == STANDS { Some((BoatState::at(f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle)), false)) } else { None };
                let last = self.boats.as_ref().filter(|b| b.own() == Some(m.id)).and_then(|b| b.driven.map(|d| (d.state, false)));
                let (state, counted) = told.or(lies).or(last).unwrap_or((BoatState::at(f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle)), false));
                boat = Some(Own { id: m.id, kind: s.style, paint: s.paint, state: state, counted: counted });
            }
        }
        led.seen = car.clone();
        if led.jumped {
            led.jumped = false;
        }
        let speed = speed_of(led);
        self.show_ride(car.as_ref(), saddle.as_ref(), boat.as_ref(), pedal, bump, input);
        self.sit_aboard(m, first, dt);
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

    // One's own figure in a boat: on its seat, or standing at the ferry's rail. `first`: the frame in which one got in.
    fn sit_aboard(&mut self, m: Mine, first: bool, dt: f32) {
        let (world, seconds) = (&self.world, self.seconds);
        let a = match self.boats.as_ref().and_then(|b| b.find(world, m.id, seconds)) {
            Some(a) => a,
            None => return,
        };
        match boatshown::aboard(&a, m.place) {
            Aboard::Sits(seat) => {
                self.ch.sit(seat, dt);
                self.ch.x = a.x;
                self.ch.y = a.y;
                self.ch.z = a.pose.z;
                self.ch.yaw = bikes::yaw_of(a.angle);
            }
            Aboard::Stands(at, yaw) => {
                if first || self.ch.seated() {
                    self.ch.place(at[0], at[1], yaw);
                }
                self.ch.x = at[0];
                self.ch.y = at[1];
                self.ch.z = at[2];
                self.ch.yaw = yaw;
                self.ch.animate(dt);
            }
        }
    }

    // A frame in an aircraft. The pilot's keys go ahead to it, as the driver's do; a passenger's are only answered. F held in the air is
    // the way out of the door, which the server is asked for: nothing goes ahead of its word.
    fn aircraft_shared(&mut self, input: &Input, m: Mine) -> f32 {
        let dt = input.dt;
        let scale = self.mouse_sens / MOUSE_SENS;
        // (whether a passenger is in the air, which makes F a jump: said here, where the ground under the aircraft is sure to be built,
        // for the frame's later streaming goes by the camera)
        if m.place != 0 {
            if let Some(l) = self.led.as_mut() {
                l.up = match l.convoy.rolling.iter().find(|r| r.id == m.id) {
                    Some(r) => {
                        self.world.settle((r.x / 1000.0).floor() as i32, (r.y / 1000.0).floor() as i32, walker::NEAR);
                        fleetair::is_aircraft(r.kind) && height_of(&self.world, r) > flight::JUMP_AGL
                    }
                    None => false,
                };
            }
        }
        let flies = self.flies();
        let (f, led) = match (self.flight.as_mut(), self.led.as_mut()) {
            (Some(f), Some(l)) => (f, l),
            _ => return 0.0,
        };
        if !input.key_f() || !flies {
            f.jump = -1.0;
        } else if f.jump >= 0.0 {
            f.jump += dt;
            if f.jump >= flight::JUMP_HOLD - 1.0e-4 {
                led.wishes.push(Wish::Leave);
                f.jump = -1.0;
            }
        }
        // (newly at the stick, it is in the middle)
        if m.place == 0 && !f.at_stick {
            f.stick = VirtualStick::new();
        }
        let mut press = if m.place == 0 { f.press_of(input, scale) } else { driving_keys(input, None) };
        if m.place != 0 {
            press.yaw = walker::turn_of(self.cam.yaw);
            press.pitch = walker::turn_of(self.cam.pitch + PI * 0.5);
        }
        if led.took {
            // (the R that took the stick is not the flaps' R)
            press.held &= !FLAPS;
        }
        led.advance(&mut self.world, &mut self.ch, &press, dt);
        led.bump = 0.0;
        led.jumped = false;
        led.seen = None;
        let stick = if m.place == 0 { led.stick_shown().map(|(before, now, part, off)| flightshown::Stick { id: m.id, before: before, now: now, part: part, off: off }) } else { None };
        let seat = match (&stick, led.convoy.stand(m.id)) {
            (None, Some(s)) => Some(led.convoy.rolling.iter().find(|r| r.id == m.id).cloned().unwrap_or_else(|| parked(&self.world, m.id, s, led.convoy.seats(m.id)))),
            _ => None,
        };
        f.show(&mut self.world, stick.as_ref(), seat.as_ref().map(|r| (r, m.place)), input, scale);
        let at = match (&seat, f.aboard) {
            (Some(r), _) => Some((r.x, r.y, r.z)),
            (None, true) => Some(f.pos_game()),
            (None, false) => None,
        };
        if let Some((x, y, z)) = at {
            self.ch.x = x;
            self.ch.y = y;
            self.ch.z = z;
        }
        self.ch.speed = 0.0;
        if f.aboard {
            let (x, y, alt) = f.eye_game();
            self.cam.x = x;
            self.cam.y = y;
            self.cam.alt = alt;
        }
        self.world.step_doors(dt as f64);
        led.shelves.wait(dt);
        led.shelves.keep(&self.world, self.ch.x, self.ch.y);
        led.shelves.swing(&self.world, dt as f64);
        let speed = speed_of(led).abs() as f32;
        self.show_ride(None, None, None, 0.0, 0.0, input);
        self.show_fall(None, input);
        speed
    }

    // Nothing of an aircraft or a fall is one's own.
    fn show_sky(&mut self, input: &Input) {
        if let Some(f) = self.flight.as_mut() {
            f.jump = -1.0;
            f.show(&mut self.world, None, None, input, self.mouse_sens / MOUSE_SENS);
        }
        self.show_fall(None, input);
    }

    // One has come down, here or by the server's word.
    fn come_down(&mut self) {
        let l = match self.led.as_mut().and_then(|l| l.landed.take()) {
            Some(l) => l,
            None => return,
        };
        self.show_landing(&l);
    }

    // A frame in the air, after a jump. The keys go ahead to the fall (led.rs); the mouse turns the camera, which says where one turns to.
    fn fall_shared(&mut self, input: &Input) -> f32 {
        let dt = input.dt;
        let led = match self.led.as_mut() {
            Some(l) => l,
            None => return 0.0,
        };
        led.aboard = false;
        led.seen = None;
        led.nearby = None;
        led.door = None;
        led.target = None;
        led.strikes = false;
        led.pressed = input.has(KEY_E);
        led.pressed_r = input.key_r();
        led.bump = 0.0;
        led.jumped = false;
        let d = match led.falling() {
            Some(d) => d,
            None => {
                // (out of the door, and no word yet of how one falls: the camera stays, and the inputs go)
                let press = Press { ahead: 128, aside: 128, held: 0, yaw: walker::turn_of(self.cam.yaw), pitch: walker::turn_of(PI * 0.5) };
                led.advance(&mut self.world, &mut self.ch, &press, dt);
                self.world.step_doors(dt as f64);
                self.show_sky(input);
                return 0.0;
            }
        };
        let was = d.dive();
        if self.dive.is_none() {
            // just out: the camera behind, looking as one flew
            self.boom = Boom::new(was.yaw);
            self.snap = true;
            self.landed = None;
            if let Some(f) = self.flight.as_mut() {
                f.show(&mut self.world, None, None, input, self.mouse_sens / MOUSE_SENS);
            }
        }
        self.look_in_air(input);
        let press = self.dive_keys(&d, input);
        let led = match self.led.as_mut() {
            Some(l) => l,
            None => return 0.0,
        };
        led.advance(&mut self.world, &mut self.ch, &press, dt);
        let now = led.falling();
        let shown = led.fall_shown().map(|(before, now, part, off)| flightshown::Fall { before: before, now: now, part: part, off: off });
        let mut speed = 0.0;
        match now {
            Some(n) => {
                speed = (n.dive().speed_ahead() * GU) as f32;
                self.show_fall(shown.as_ref(), input);
            }
            None => {
                self.come_down();
                if let Some(l) = self.led.as_ref() {
                    let s = l.shown();
                    self.ch.show_as(&s, &self.world);
                }
                self.ch.animate(dt);
                let v = self.boom.update(&self.world, &self.ch, 0.0, false, dt, self.snap, &mut self.obs_scratch);
                self.cam.x = v.x;
                self.cam.y = v.y;
                self.cam.alt = v.alt;
                self.cam.yaw = v.yaw;
                self.cam.pitch = v.pitch;
            }
        }
        self.world.step_doors(dt as f64);
        if let Some(led) = self.led.as_mut() {
            led.shelves.wait(dt);
            led.shelves.keep(&self.world, self.ch.x, self.ch.y);
            led.shelves.swing(&self.world, dt as f64);
        }
        speed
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
