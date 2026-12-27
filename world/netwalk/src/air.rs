// Flying and jumping together (docs/design/vehicles.md, "Aircraft, jumps and parachutes"; tools/check-together.sh). No server: none lets anybody
// into an aircraft yet, so there is a stand-in for its word here, which steps the same code (fleet::step, fleetair::dive, walker::walk) by the
// document's rules in a world of its own. The players are the game itself (Game::enable_shared), driven by keys and the mouse, with netplay's
// session, over a line that is slow, loses reports and inputs, and breaks. Also: the same keys give the same flight as in the game for one
// (flightkeys.rs). The clock is the check's own: nothing here waits.

use std::collections::VecDeque;

use fang::host::{Input, BUTTON_LEFT, KEY_B, KEY_BRAKE, KEY_CTRL, KEY_DOWN, KEY_E, KEY_F, KEY_FIRE, KEY_LEFT, KEY_Q, KEY_R, KEY_RIGHT, KEY_THRUST, KEY_UP};
use fang::math::{Vec3, PI};
use netplay::{Player, Session};
use wire_rs::ask::{self, Ask};
use wire_rs::tell::{self, Own, Roll, Tell};
use worldlib::character::Character;
use worldlib::fleet::{self, Home, Ride, Stand, ROLLS};
use worldlib::fleetair::{self, DIVER, HELICOPTER, PLANE};
use worldlib::flight::{Flight, GU};
use worldlib::game::{Game, SEEDS};
use worldlib::obstacle::Obstacle;
use worldlib::ride::{Aircraft, DiveRide, Flown};
use worldlib::skydive;
use worldlib::standin;
use worldlib::walker::{self, Feet, Press};
use worldlib::world::{self, World};
use worldgen::airfield::{Airfield, HALF_LEN};

use crate::{Check, Dice, Pipe, VIEW};

pub const FRAME: f64 = 1.0 / 60.0; // a player's; the stand-in steps at every second one
const DELAY: f64 = 0.12; // seconds each way,
const JITTER: f64 = 0.04; // and so much more or less
const GONE_SECONDS: f64 = 5.0; // that a line is broken
const STRIP: f32 = (HALF_LEN / GU) as f32; // metres: half a runway

// ---------------------------------------------------------------- the stand-in

struct Craft {
    id: u32,
    home: Home,
    looks: [u8; 3],
    ride: Ride,
    seats: Vec<u16>, // who sits where, 0: nobody
    moves: bool,     // it has been got into or put into the air, and has not come to rest
    wreck: bool,
    seeded: Option<Stand>, // the seed's record, until it is touched
}

struct Peer {
    up: Pipe,
    down: Pipe,
    queue: VecDeque<(u32, Press, u8)>,
    answered: u32,
    turn: u8,
    feet: Feet,
    seat: Option<(usize, u8)>,
    dive: Option<DiveRide>,
    body: Character,
    lost: bool,      // the line is broken
    deaf: u32,       // so many inputs are taken for nothing pressed,
    leap: u32,       // the next one is taken so many times over
    landed: u32,     // how often it has come down,
    killed: u32,     // and been carried off by a fall,
    crashed: u32,    // and by a crash
    asked: Vec<u8>,  // wishes other than Board and Leave, by their first byte
    struck: u32,     // inputs in the air with a blow or a use in them
    notches: i32,    // of the wheel, in all the inputs
    drops: u32,      // inputs still to be lost
}

struct Host {
    world: World,
    crafts: Vec<Craft>,
    peers: Vec<Peer>,
    near: Vec<Obstacle>,
    step: u32,
    now: f64,
    dice: Dice,
    loses: u32, // in a hundred: reports and inputs that are lost
    lands: Vec<(usize, Feet)>,
}

fn own_of(f: &Feet) -> Own {
    Own { x: f.x, y: f.y, z: f.z, road: f.road, depth: f.depth, yaw: f.yaw, speed: f.speed, aside: f.aside, legs: f.legs, state: f.state }
}

impl Host {
    fn late(&mut self) -> f64 {
        DELAY + JITTER * ((self.dice.below(2001) as f64) / 1000.0 - 1.0)
    }

    fn say(&mut self, p: usize, t: Tell) {
        if self.peers[p].lost {
            return;
        }
        let late = self.late();
        let now = self.now;
        self.peers[p].down.put(now, late, tell::write(&t));
    }

    fn stand_of(&self, c: usize) -> Stand {
        let k = &self.crafts[c];
        if let Some(s) = k.seeded {
            return s;
        }
        let mut s = fleet::stands(&k.ride, &k.home, k.looks);
        if !k.wreck && (k.moves || k.seats.iter().any(|w| *w != 0)) {
            s.how = ROLLS;
        }
        s
    }

    fn stands_of(&self, c: usize) -> Tell {
        let s = self.stand_of(c);
        let k = &self.crafts[c];
        Tell::Stands { id: k.id, kind: s.home.kind, area_x: (s.home.cx + 32768) as u16, area_y: (s.home.cy + 32768) as u16, n: s.home.n, how: s.how, x: s.x, y: s.y, angle: s.angle, style: s.style, look: s.look, paint: s.paint, z: s.z, pitch: s.pitch, roll: s.roll, seats: k.seats.clone() }
    }

    // A craft has another record: the stand-in's own world has it, and everybody is told.
    fn tell_stands(&mut self, c: usize) {
        let s = self.stand_of(c);
        let id = self.crafts[c].id;
        self.world.fleet_put(id, &s);
        for p in 0..self.peers.len() {
            let t = self.stands_of(c);
            self.say(p, t);
        }
    }

    fn settle_at(&mut self, chunk: [i32; 2]) {
        self.world.settle(chunk[0], chunk[1], walker::NEAR);
    }

    fn seat(&mut self, p: usize, c: usize, place: u8) {
        if let Some((was, at)) = self.peers[p].seat {
            self.crafts[was].seats[at as usize] = 0;
        }
        self.crafts[c].seats[place as usize] = p as u16 + 1;
        self.crafts[c].moves = true;
        self.crafts[c].seeded = None;
        self.peers[p].seat = Some((c, place));
        self.peers[p].dive = None;
        self.peers[p].turn = self.peers[p].turn.wrapping_add(1);
        let (turn, id) = (self.peers[p].turn, self.crafts[c].id);
        self.say(p, Tell::Seated { turn: turn, id: id, place: place });
        self.tell_stands(c);
    }

    // Out of a seat: `how` is Tell::Seated's `place` on foot.
    fn unseat(&mut self, p: usize, how: u8) {
        if let Some((c, at)) = self.peers[p].seat.take() {
            self.crafts[c].seats[at as usize] = 0;
            self.peers[p].turn = self.peers[p].turn.wrapping_add(1);
            let turn = self.peers[p].turn;
            self.say(p, Tell::Seated { turn: turn, id: 0, place: how });
            self.tell_stands(c);
        }
    }

    fn carry_off(&mut self, p: usize, why: u8) {
        let spot = self.spot_of(p);
        self.peers[p].dive = None;
        self.peers[p].feet = spot;
        self.say(p, Tell::Moved { why: why });
    }

    // Where a player arrives: at the landing, one beside the other.
    fn spot_of(&mut self, p: usize) -> Feet {
        let (x, y) = walker::landing(&self.world);
        let x = x + 40.0 * p as f64;
        self.settle_at([(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32]);
        let mut body = Character::new();
        body.place(x, y, 0.0);
        body.ground(&self.world);
        body.feet()
    }

    fn wish(&mut self, p: usize, ask: Ask) {
        match ask {
            Ask::Board { kind, area_x, area_y, n, id, place } => {
                let home = Home { kind: kind, cx: area_x as i32 - 32768, cy: area_y as i32 - 32768, n: n };
                let c = match self.crafts.iter().position(|k| (id != 0 && k.id == id) || k.home == home) {
                    Some(c) => c,
                    None => return,
                };
                let within = self.peers[p].seat.map_or(false, |s| s.0 == c);
                if !within {
                    let feet = self.peers[p].feet;
                    self.settle_at(feet.chunk());
                    let stand = self.stand_of(c);
                    if self.peers[p].dive.is_some() || !fleet::reaches(&self.world, &feet, &stand, &mut self.near) {
                        return;
                    }
                }
                let free = |k: &Craft, at: u8| (at as usize) < k.seats.len() && k.seats[at as usize] == 0;
                let at = if free(&self.crafts[c], place) {
                    place
                } else if place == 255 {
                    match (0..self.crafts[c].seats.len()).find(|i| self.crafts[c].seats[*i] == 0) {
                        Some(i) => i as u8,
                        None => return,
                    }
                } else {
                    return;
                };
                self.seat(p, c, at);
            }
            Ask::Leave => {
                let (c, at) = match self.peers[p].seat {
                    Some(s) => s,
                    None => return,
                };
                if let Some(d) = self.crafts[c].ride.jump() {
                    self.peers[p].dive = Some(d);
                    self.peers[p].feet = fleetair::feet_of(&d);
                    self.unseat(p, 3);
                } else if self.crafts[c].ride.slow() {
                    let ride = self.crafts[c].ride;
                    if let Some(f) = fleet::beside(&self.world, &ride, at, false, &mut self.near) {
                        self.peers[p].feet = f;
                        self.unseat(p, 0);
                    }
                }
            }
            Ask::Step { .. } | Ask::House { .. } | Ask::Looks { .. } => {}
            _ => self.peers[p].asked.push(0),
        }
    }

    // One input of a player: what it moves goes one step on.
    fn input(&mut self, p: usize, seq: u32, press: Press, turn: u8) {
        self.peers[p].notches += (press.held >> 8) as u8 as i8 as i32;
        let mut counts = turn == self.peers[p].turn;
        if self.peers[p].deaf > 0 {
            self.peers[p].deaf -= 1;
            counts = false;
        }
        let times = self.peers[p].leap.max(1);
        self.peers[p].leap = 0;
        for _ in 0..times {
            self.step_of(p, &press, counts);
        }
        self.peers[p].answered = seq;
    }

    fn step_of(&mut self, p: usize, press: &Press, counts: bool) {
        if let Some(mut d) = self.peers[p].dive {
            if press.held & (standin::SWING) != 0 {
                self.peers[p].struck += 1;
            }
            let pressed = if counts { *press } else { fleetair::still_diving(&d) };
            self.settle_at(d.chunk());
            match fleetair::dive(&self.world, &mut d, &pressed) {
                None => {
                    self.peers[p].dive = Some(d);
                    self.peers[p].feet = fleetair::feet_of(&d);
                }
                Some(l) => {
                    self.peers[p].dive = None;
                    self.peers[p].feet = fleetair::lands(&self.world, &l, &mut self.near);
                    self.peers[p].landed += 1;
                    let (turn, feet) = (self.peers[p].turn, self.peers[p].feet);
                    self.lands.push((p, feet));
                    self.say(p, Tell::Seated { turn: turn, id: 0, place: 4 });
                    if fleetair::kills(&l) {
                        self.peers[p].killed += 1;
                        self.carry_off(p, 3);
                    }
                }
            }
            return;
        }
        if let Some((c, at)) = self.peers[p].seat {
            if at == 0 && !self.crafts[c].wreck {
                let pressed = if counts { *press } else { self.crafts[c].ride.still(press) };
                self.fly(c, Some(&pressed));
            }
            return;
        }
        let pressed = if counts { *press } else { fleet::still(press) };
        let mut feet = self.peers[p].feet;
        self.settle_at(feet.chunk());
        walker::walk(&self.world, &mut self.peers[p].body, &mut feet, &pressed, &mut self.near);
        self.peers[p].feet = feet;
    }

    fn fly(&mut self, c: usize, press: Option<&Press>) {
        for chunk in fleet::chunks_soon(&self.crafts[c].ride) {
            self.settle_at(chunk);
        }
        let mut ride = self.crafts[c].ride;
        let went = fleet::step(&mut self.world, &mut ride, press, &mut self.near);
        self.crafts[c].ride = ride;
        if went.fell {
            self.crash(c);
        } else if went.rests && press.is_none() && self.crafts[c].seats.iter().all(|w| *w == 0) {
            self.crafts[c].moves = false;
            self.tell_stands(c);
        }
    }

    fn crash(&mut self, c: usize) {
        for p in 0..self.peers.len() {
            if self.peers[p].seat.map_or(false, |s| s.0 == c) {
                self.peers[p].crashed += 1;
                self.unseat(p, 2);
                self.carry_off(p, 2);
            }
        }
        self.crafts[c].wreck = true;
        self.tell_stands(c);
    }

    fn step(&mut self) {
        self.step += 1;
        let mut eyes: Vec<[i32; 2]> = Vec::new();
        for p in self.peers.iter() {
            eyes.push(p.feet.chunk());
            if let Some(d) = &p.dive {
                eyes.extend(fleetair::dive_soon(d));
            }
        }
        for k in self.crafts.iter() {
            eyes.extend(fleet::chunks_soon(&k.ride));
        }
        self.world.set_eyes(&eyes);
        for p in 0..self.peers.len() {
            while let Some(m) = self.peers[p].up.get(self.now) {
                match ask::read(&m) {
                    Some(Ask::Step { seq, ahead, aside, held, yaw, pitch, turn }) => {
                        if self.peers[p].drops > 0 {
                            self.peers[p].drops -= 1;
                        } else if self.dice.below(100) >= self.loses {
                            self.peers[p].queue.push_back((seq, Press { ahead: ahead, aside: aside, held: held, yaw: yaw, pitch: pitch }, turn));
                        }
                    }
                    Some(a) => self.wish(p, a),
                    None => self.peers[p].asked.push(255),
                }
            }
            let due = if self.peers[p].queue.len() > 3 { 2 } else { 1 };
            for _ in 0..due {
                if let Some((seq, press, turn)) = self.peers[p].queue.pop_front() {
                    self.input(p, seq, press, turn);
                }
            }
        }
        // what nobody flies, and what a pilot with a broken line flies with nothing pressed
        for c in 0..self.crafts.len() {
            let pilot = self.crafts[c].seats[0] as usize;
            if self.crafts[c].wreck || !self.crafts[c].moves {
                continue;
            }
            if pilot == 0 {
                self.fly(c, None);
            } else if self.peers[pilot - 1].lost {
                let still = fleetair::still_flying();
                self.fly(c, Some(&still));
            }
        }
        for p in 0..self.peers.len() {
            if self.peers[p].lost || self.dice.below(100) < self.loses {
                continue;
            }
            let answered = self.peers[p].answered;
            let feet = match self.peers[p].seat {
                Some((c, at)) => fleet::seat(&self.world, &self.crafts[c].ride, at),
                None => self.peers[p].feet,
            };
            let waiting = self.peers[p].queue.len() as u8;
            self.say(p, Tell::Now { step: self.step, answered: answered, waiting: waiting, own: own_of(&feet), others: Vec::new() });
            // (in order behind it, on one line: the two are not lost apart)
            if let Some(d) = self.peers[p].dive {
                self.say(p, Tell::Ride { step: self.step, answered: answered, id: 0, kind: DIVER, bits: d.bytes() });
            } else if let Some((c, 0)) = self.peers[p].seat {
                let k = &self.crafts[c];
                let (id, kind, bits) = (k.id, k.ride.kind(), k.ride.bytes());
                self.say(p, Tell::Ride { step: self.step, answered: answered, id: id, kind: kind, bits: bits });
            }
            let mut list: Vec<Roll> = Vec::new();
            for k in self.crafts.iter() {
                if k.moves && !k.wreck {
                    let r = fleet::rolls(&k.ride);
                    list.push(Roll { id: k.id, x: r.x, y: r.y, z: r.z, angle: r.yaw, pitch: r.pitch, roll: r.roll, steer: r.wheel, speed: r.speed });
                }
            }
            if list.len() > 0 {
                self.say(p, Tell::Rolls { step: self.step, list: list });
            }
        }
    }
}

// ---------------------------------------------------------------- the players

pub struct Seat {
    pub game: Box<Game>,
    pub session: Session,
    pub keys: u64,
    buttons: u8,
    dx: i32,
    dy: i32,
    wheel: i32,
    pub notices: Vec<String>,
}

impl Seat {
    pub fn new() -> Seat {
        let mut game = Box::new(Game::with_options(VIEW, true, true, false));
        game.world.pictures = false;
        game.world.radius = world::R_MIN;
        game.enable_shared();
        let player = Player { name: String::from("P"), looks: Vec::new(), key: Vec::new(), word: String::new() };
        Seat { game: game, session: Session::new(player, 0), keys: 0, buttons: 0, dx: 0, dy: 0, wheel: 0, notices: Vec::new() }
    }

    pub fn hear(&mut self, m: &[u8]) -> bool {
        let g = &mut *self.game;
        match g.led.as_mut() {
            Some(led) => self.session.hear(m, led, &mut g.world, &mut g.ch),
            None => false,
        }
    }

    pub fn frame(&mut self) {
        let input = Input { keys: self.keys, dt: FRAME as f32, buttons: self.buttons, dx: self.dx, dy: self.dy, wheel: self.wheel };
        self.game.update(&input);
        self.dx = 0;
        self.dy = 0;
        if let Some(led) = self.game.led.as_mut() {
            self.session.advance(led, FRAME as f32);
        }
        self.notices.append(&mut self.session.notices);
    }
}

struct Sim {
    host: Host,
    seats: Vec<Seat>,
    frames: u64,
    wrong: u32,  // messages that a client did not understand
}

impl Sim {
    fn led(&self, p: usize) -> &worldlib::led::Led {
        self.seats[p].game.led.as_ref().unwrap()
    }

    fn frame(&mut self) {
        self.host.now = self.frames as f64 * FRAME;
        for p in 0..self.seats.len() {
            while let Some(m) = self.host.peers[p].down.get(self.host.now) {
                if !self.seats[p].hear(&m) {
                    self.wrong += 1;
                }
            }
            self.seats[p].frame();
            for m in self.seats[p].session.post() {
                if !self.host.peers[p].lost {
                    let late = self.host.late();
                    let now = self.host.now;
                    self.host.peers[p].up.put(now, late, m);
                }
            }
        }
        if self.frames % 2 == 1 {
            self.host.step();
        }
        self.frames += 1;
    }

    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds / FRAME).round() as u64 {
            self.frame();
        }
    }

    // Frame by frame until `done`, at most `most` seconds; `fly` sets the keys before each. Says whether it came to be.
    fn until(&mut self, most: f64, fly: &mut dyn FnMut(&mut Sim), done: &dyn Fn(&Sim) -> bool) -> bool {
        for _ in 0..(most / FRAME).round() as u64 {
            if done(self) {
                return true;
            }
            fly(self);
            self.frame();
        }
        done(self)
    }

    // A key held for a while, and let go.
    fn press(&mut self, p: usize, key: u64, seconds: f64) {
        self.seats[p].keys |= key;
        self.run(seconds);
        self.seats[p].keys &= !key;
    }

    fn cut(&mut self, p: usize) {
        self.host.peers[p].lost = true;
        self.host.peers[p].up = Pipe::new();
        self.host.peers[p].down = Pipe::new();
        let s = &mut self.seats[p];
        if let Some(led) = s.game.led.as_mut() {
            s.session.lost(led);
        }
    }

    // The line is there again: welcomed, told how everything stands, and where one sits.
    fn join(&mut self, p: usize) {
        self.host.peers[p].lost = false;
        self.host.peers[p].queue.clear();
        self.host.peers[p].answered = 0;
        self.host.peers[p].turn = 0;
        self.host.say(p, Tell::Welcome { who: p as u16 + 1, step: self.host.step, key: Vec::new(), seed: Vec::new(), island: 0, options: 0 });
        for c in 0..self.host.crafts.len() {
            let t = self.host.stands_of(c);
            self.host.say(p, t);
        }
        if let Some((c, at)) = self.host.peers[p].seat {
            self.host.peers[p].turn = 1;
            let id = self.host.crafts[c].id;
            self.host.say(p, Tell::Seated { turn: 1, id: id, place: at });
        } else if self.host.peers[p].dive.is_some() {
            self.host.peers[p].turn = 1;
            self.host.say(p, Tell::Seated { turn: 1, id: 0, place: 3 });
        }
    }

    // What has been checked and corrected of one's own so far.
    fn counts(&self, p: usize) -> (u32, u32) {
        (self.led(p).checked, self.led(p).corrected)
    }
}

// ---------------------------------------------------------------- the pilot

// The mouse moves the stick towards (x, y): right and pull, -1 to 1.
pub fn stick(s: &mut Seat, x: f32, y: f32) {
    let (at_x, at_y) = match &s.game.flight {
        Some(f) => (f.stick.x, f.stick.y),
        None => return,
    };
    s.dx = ((x - at_x) * 90.0).round() as i32;
    s.dy = ((y - at_y) * 90.0).round() as i32;
}

pub fn wrap(a: f32) -> f32 {
    let mut a = a;
    while a > PI {
        a -= 2.0 * PI;
    }
    while a < -PI {
        a += 2.0 * PI;
    }
    a
}

fn plane_of(h: &Host, c: usize) -> flightlib::model::Plane {
    match h.crafts[c].ride {
        Ride::Air(r) => r.body().plane,
        _ => unreachable!(),
    }
}

fn agl(h: &Host, c: usize) -> f32 {
    plane_of(h, c).readouts().altitude_agl
}

// The An-2 held at a height and a heading, by the stick and the lever, from what the stand-in's aircraft shows (as one reads the dials).
fn hold(sim: &mut Sim, p: usize, c: usize, height: f32, heading: f32, speed: f32) {
    let plane = plane_of(&sim.host, c);
    let rd = plane.readouts();
    let (_bank, _pitch, hd) = plane.bank_pitch_heading();
    let y = ((height - rd.altitude_agl) * 0.02 - rd.vertical_speed * 0.03).max(-0.4).min(0.6);
    let x = (1.5 * wrap(heading - hd)).max(-0.5).min(0.5);
    let s = &mut sim.seats[p];
    s.keys &= !(KEY_THRUST | KEY_CTRL);
    if rd.ias_kmh < speed - 6.0 {
        s.keys |= KEY_THRUST;
    } else if rd.ias_kmh > speed + 6.0 {
        s.keys |= KEY_CTRL;
    }
    stick(s, x, y);
}

// ---------------------------------------------------------------- the airfield

struct Field {
    af: Airfield,
    homes: [Home; 2], // the An-2's, the helicopter's
}

fn find_field(world: &mut World) -> Option<Field> {
    let (lx, ly) = walker::landing(world);
    let af = world.airfield_near(lx, ly)?;
    let (cx, cy) = ((af.cx / 1000.0).floor() as i32, (af.cy / 1000.0).floor() as i32);
    let mut homes: [Option<Home>; 2] = [None, None];
    for y in cy - 12..cy + 13 {
        for x in cx - 12..cx + 13 {
            for p in fleetair::parked_in(world, x, y) {
                let k = (p.kind == HELICOPTER) as usize;
                let near = (p.x - af.cx) * (p.x - af.cx) + (p.y - af.cy) * (p.y - af.cy) < (400.0 * GU) * (400.0 * GU);
                if near && homes[k].is_none() {
                    homes[k] = Some(Home { kind: p.kind, cx: x, cy: y, n: 0 });
                }
            }
        }
    }
    Some(Field { af: af, homes: [homes[0]?, homes[1]?] })
}

// A sim of `players`, each beside the aircraft that it is to get into (0: the An-2, 1: the helicopter; `spots`).
fn sim_of(players: usize, spots: &[usize]) -> (Sim, Field) {
    let mut world = World::for_many(SEEDS[walker::SEED], VIEW);
    world.pictures = false;
    walker::dress(&mut world);
    world.set_fleet(true);
    let field = find_field(&mut world).expect("an airfield with its two aircraft near the landing");
    let mut host = Host { world: world, crafts: Vec::new(), peers: Vec::new(), near: Vec::new(), step: 0, now: 0.0, dice: Dice { s: 11 }, loses: 0, lands: Vec::new() };
    for (k, home) in field.homes.iter().enumerate() {
        let chunk = [home.cx, home.cy];
        host.world.set_eyes(&[chunk]);
        host.settle_at(chunk);
        let stand = fleet::seeded(&mut host.world, home).expect("the seed's aircraft");
        let ride = fleet::starts(&host.world, &stand);
        let places = fleetair::places(home.kind) as usize;
        host.crafts.push(Craft { id: k as u32 + 1, home: *home, looks: [stand.style, stand.look, stand.paint], ride: ride, seats: vec![0; places], moves: false, wreck: false, seeded: Some(stand) });
    }
    let mut seats = Vec::new();
    for p in 0..players {
        let craft = spots[p];
        let ride = host.crafts[craft].ride;
        let chunk = ride.chunk();
        host.world.set_eyes(&[chunk]);
        host.settle_at(chunk);
        // (on the two sides, one behind the other)
        let feet = fleet::beside(&host.world, &ride, p as u8, true, &mut host.near).expect("room beside an aircraft");
        host.peers.push(Peer { up: Pipe::new(), down: Pipe::new(), queue: VecDeque::new(), answered: 0, turn: 0, feet: feet, seat: None, dive: None, body: Character::new(), lost: false, deaf: 0, leap: 0, landed: 0, killed: 0, crashed: 0, asked: Vec::new(), struck: 0, notches: 0, drops: 0 });
        seats.push(Seat::new());
    }
    let mut sim = Sim { host: host, seats: seats, frames: 0, wrong: 0 };
    for p in 0..players {
        sim.join(p);
    }
    sim.run(2.0);
    (sim, field)
}

impl Sim {
    // A craft somewhere else than its own place: on the ground, or `up` metres over it, flying at `speed` m/s.
    fn put_craft(&mut self, c: usize, x: f64, y: f64, angle: f64, up: f32, speed: f32) {
        let chunk = [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32];
        self.host.world.set_eyes(&[chunk]);
        self.host.settle_at(chunk);
        let kind = self.host.crafts[c].home.kind;
        let mut flown = fleetair::stood(&self.host.world, kind, x, y, angle);
        if up > 0.0 {
            let mut body: Aircraft = flown.body();
            body.plane.pos.y += up;
            let nose = body.plane.att.rotate(Vec3::new(0.0, 0.0, -1.0));
            let flat = Vec3::new(nose.x, 0.0, nose.z).normalized();
            body.plane.vel = flat * speed;
            body.player.parking = false;
            body.plane.running = true;
            if body.rotor {
                body.assist = true;
                body.plane.rpm = 327.0;
                if let Some(h) = body.plane.heli.as_mut() {
                    h.collective = 0.55;
                    h.collective_cmd = 0.55;
                    h.lever = 0.55;
                }
            } else {
                body.plane.rpm = 2000.0;
                body.plane.throttle = 0.7;
                body.player.lever = 0.7;
            }
            flown = Flown { air: body.ride(), alone: 0 };
            self.host.crafts[c].moves = true;
        }
        self.host.crafts[c].ride = Ride::Air(flown);
        self.host.crafts[c].seeded = None;
        self.host.tell_stands(c);
    }
}

// ---------------------------------------------------------------- the same keys, the same flight

fn apart(a: Vec3, b: Vec3) -> f32 {
    (a - b).length()
}

// The same frames of keys and mouse, 60 s of 1/30 s: the game for one (Flight::step_aboard), and the step that the server and a client take
// with what flightkeys.rs makes of them. Returns the steps that differ in a bit, the farthest that the two were apart, and how high it was.
fn same_flight(rotor: bool, mouse: bool) -> (u32, f32, f32) {
    let mut one = World::with_max(SEEDS[walker::SEED], VIEW);
    one.pictures = false;
    let (lx, ly) = walker::landing(&one);
    let af = one.airfield_near(lx, ly).expect("an airfield");
    let mut two = World::with_max(SEEDS[walker::SEED], VIEW);
    two.pictures = false;
    two.airfield_near(lx, ly);
    // (the ground has to be there before anything is put on it)
    // (from the runway's end, along it: from the apron a take-off runs into what stands beside it)
    let back = HALF_LEN - 25.0 * GU;
    let start = (af.cx - af.dx * back, af.cy - af.dy * back);
    one.settle((start.0 / 1000.0).floor() as i32, (start.1 / 1000.0).floor() as i32, walker::NEAR);
    two.settle((start.0 / 1000.0).floor() as i32, (start.1 / 1000.0).floor() as i32, walker::NEAR);
    let mut f = Flight::new();
    f.park_fresh(&one, &af);
    if rotor {
        f.swap();
    }
    // (the other one is out of the way: the step knows of none)
    let body = fleetair::stood(&one, if rotor { HELICOPTER } else { PLANE }, start.0, start.1, (af.dy).atan2(af.dx)).body();
    f.plane = body.plane;
    f.origin = body.origin;
    f.board();
    let mut keys = Flight::new();
    let flown = Flown { air: Aircraft::boarded(rotor, f.plane, f.origin).ride(), alone: 0 };
    let mut ride = Ride::Air(flown);
    let mut near: Vec<Obstacle> = Vec::new();
    let mut dice = Dice { s: 5 };
    let (mut differ, mut far, mut high) = (0, 0.0_f32, 0.0_f32);
    let mut held = 0u64;
    for t in 0..1800u32 {
        // (the engine starts first, and the hand on the mouse waits for it too: while the tail comes up on the roll, the wheels on the ground
        // make up to 0.7 m by the end out of the mouse's 32767ths)
        let late = if rotor { 180 } else { 105 };
        let sec = (t as f32 - late as f32) / 30.0;
        let rd = f.plane.readouts();
        high = high.max(rd.altitude_agl);
        let mut k = 0u64;
        if rotor {
            if sec < 7.0 {
                k |= KEY_THRUST;
            } else if sec > 9.0 && sec < 9.5 {
                k |= KEY_CTRL;
            }
            if sec > 45.0 && sec < 47.0 {
                k |= KEY_CTRL;
            }
            if sec > 12.0 && sec < 15.0 {
                k |= KEY_UP;
            }
            if sec > 18.0 && sec < 19.0 {
                k |= KEY_DOWN;
            }
            if sec > 22.0 && sec < 23.0 {
                k |= KEY_RIGHT;
            }
            if sec > 26.0 && sec < 28.0 {
                k |= KEY_Q;
            }
            if (sec > 30.0 && sec < 30.2) || (sec > 40.0 && sec < 40.2) {
                k |= KEY_B;
            }
        } else {
            // full power, the tail up, off at 110 km/h, then turns
            if sec < 9.0 {
                k |= KEY_THRUST;
            }
            if rd.ias_kmh > 105.0 && rd.altitude_agl < 40.0 && rd.pitch_deg < 8.0 {
                k |= KEY_DOWN;
            }
            if sec > 25.0 && sec < 27.0 {
                k |= KEY_RIGHT;
            }
            if sec > 32.0 && sec < 34.0 {
                k |= KEY_LEFT;
            }
            if sec > 36.0 && sec < 37.0 {
                k |= KEY_E;
            }
            if sec > 42.0 && sec < 43.0 {
                k |= KEY_Q;
            }
            // (on the roll: the wheel brakes)
            if sec > 3.0 && sec < 3.3 {
                k |= KEY_BRAKE;
            }
            if (sec > 38.0 && sec < 38.2) || (sec > 39.0 && sec < 39.2) {
                k |= KEY_R;
            }
            if sec > 45.0 && sec < 46.0 {
                k |= KEY_B;
            }
            if sec > 48.0 && sec < 49.0 {
                k |= KEY_FIRE;
            }
            if sec > 50.0 && sec < 52.0 {
                k |= KEY_CTRL;
            }
        }
        held = if t >= late && (t - late) % 30 == 0 { dice.below(4) as u64 } else { held };
        let (mut dx, mut dy) = (0, 0);
        if mouse && t > late + 300 && held == 1 {
            dx = dice.below(7) as i32 - 3;
            dy = dice.below(5) as i32 - 2;
        }
        let input = Input { keys: k, dt: 1.0 / 30.0, buttons: 0, dx: dx, dy: dy, wheel: 0 };
        f.step_aboard(&mut one, &input, 1.0);
        let press = keys.press_of(&input, 1.0);
        let at = match ride {
            Ride::Air(r) => fleetair::air_of(&r).at,
            _ => unreachable!(),
        };
        two.stream((at[0] / 1000.0).floor() as i32, (at[1] / 1000.0).floor() as i32, 1, 0);
        fleet::step(&mut two, &mut ride, Some(&press), &mut near);
        let body = match ride {
            Ride::Air(r) => r.body(),
            _ => unreachable!(),
        };
        let a = [(f.origin.0 + f.plane.pos.x as f64), f.plane.pos.y as f64, (f.origin.1 + f.plane.pos.z as f64)];
        let b = [(body.origin.0 + body.plane.pos.x as f64), body.plane.pos.y as f64, (body.origin.1 + body.plane.pos.z as f64)];
        let d = (((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]) + (a[2] - b[2]) * (a[2] - b[2])).sqrt()) as f32;
        far = far.max(d);
        let (p, q) = (&f.plane, &body.plane);
        let same = apart(p.vel, q.vel) == 0.0 && d == 0.0 && p.att.w.to_bits() == q.att.w.to_bits() && p.att.x.to_bits() == q.att.x.to_bits() && p.att.z.to_bits() == q.att.z.to_bits();
        differ += !same as u32;
    }
    (differ, far, high)
}

fn keys_check(check: &mut Check) {
    for rotor in [false, true] {
        let name = if rotor { "the helicopter" } else { "the An-2" };
        let (differ, far, high) = same_flight(rotor, false);
        check.line(differ == 0 && high > 10.0, &format!("{}: the same keys for 60 s give the game for one's flight to the bit: {} of 1800 steps differ, up to {:.6} m apart, {:.0} m high", name, differ, far, high));
        let (differ, far, high) = same_flight(rotor, true);
        check.line(far < 0.02 && high > 10.0, &format!("{}: with the mouse's stick, which a press has in 32767ths: {} of 1800 steps differ, at most {:.4} m apart", name, differ, far));
    }
}

// ---------------------------------------------------------------- take off, a turn, a landing

// The An-2 from the runway's end: two players board, the pilot takes off, flies a circuit (two turns) and lands where it began. On a line that
// is only slow, or (`bad`) one that loses five in a hundred and breaks for five seconds in the first turn.
fn circuit(check: &mut Check, bad: bool) {
    let what = if bad { "a bad line" } else { "a slow line" };
    let (mut sim, field) = sim_of(2, &[0, 0]);
    let af = field.af;
    let heading = (af.dy as f32).atan2(af.dx as f32) + PI * 0.5;
    let along = (af.dy).atan2(af.dx);
    let back = HALF_LEN - 25.0 * GU;
    let start = (af.cx - af.dx * back, af.cy - af.dy * back);
    sim.put_craft(0, start.0, start.1, along, 0.0, 0.0);
    // (the players walk up to it: the stand-in puts them there)
    for p in 0..2 {
        let ride = sim.host.crafts[0].ride;
        let feet = fleet::beside(&sim.host.world, &ride, p as u8, true, &mut sim.host.near).expect("room beside it");
        sim.host.peers[p].feet = feet;
        sim.host.peers[p].turn = sim.host.peers[p].turn.wrapping_add(1);
        let turn = sim.host.peers[p].turn;
        sim.host.say(p, Tell::Seated { turn: turn, id: 0, place: 0 });
    }
    sim.run(3.0);
    let prompt = sim.seats[0].game.ride_prompts();
    check.line(prompt == vec![("F", "Board")], &format!("{}: beside the An-2 the screen says F Board: {:?}", what, prompt));
    sim.press(0, KEY_F, 0.1);
    sim.run(1.0);
    sim.press(1, KEY_F, 0.1);
    sim.run(1.0);
    let sits = (sim.host.peers[0].seat, sim.host.peers[1].seat);
    let flies = sim.seats.iter().all(|s| s.game.flight.as_ref().map_or(false, |f| f.aboard));
    check.line(sits == (Some((0, 0)), Some((0, 1))) && flies && sim.led(0).at_stick() && !sim.led(1).at_stick(), &format!("{}: F boards, the first at the stick, the second beside: {:?}", what, sits));
    if bad {
        sim.host.loses = 5;
    }
    let quiet = sim.counts(0);
    // the roll, and off
    let mut fly = |sim: &mut Sim| {
        let plane = plane_of(&sim.host, 0);
        let rd = plane.readouts();
        let (_bank, _pitch, hd) = plane.bank_pitch_heading();
        let s = &mut sim.seats[0];
        s.keys = KEY_THRUST;
        let y = if rd.ias_kmh > 108.0 { 0.45 } else { 0.0 };
        let x = (1.5 * wrap(heading - hd)).max(-0.3).min(0.3);
        stick(s, x, y);
    };
    // (rolling, the passenger's F is answered at once)
    sim.until(20.0, &mut fly, &|s: &Sim| plane_of(&s.host, 0).readouts().ias_kmh > 30.0);
    sim.seats[1].notices.clear();
    sim.press(1, KEY_F, 0.1);
    sim.until(1.0, &mut fly, &|_: &Sim| false);
    let told = sim.seats[1].notices.iter().any(|n| n == "Too fast to get out");
    check.line(told && sim.host.peers[1].seat == Some((0, 1)) && sim.led(1).convoy.mine.is_some(), &format!("{}: rolling, F is refused: {:?}", what, sim.seats[1].notices));
    let off = sim.until(40.0, &mut fly, &|s: &Sim| agl(&s.host, 0) > 8.0);
    let mut climb = |sim: &mut Sim| hold(sim, 0, 0, 60.0, heading, 130.0);
    sim.until(25.0, &mut climb, &|s: &Sim| {
        let p = plane_of(&s.host, 0);
        let at = (s.host.crafts[0].ride.chunk(), p.readouts().altitude_agl);
        at.1 > 50.0 && along_of(&s.host, 0, &af) > STRIP
    });
    check.line(off && agl(&sim.host, 0) > 30.0, &format!("{}: it takes off and climbs: {:.0} m over the ground", what, agl(&sim.host, 0)));
    if !bad {
        // (a frame's turn of the wheel falls between two inputs as often as not: two frames, so that one of them surely does)
        let before = sim.host.peers[0].notches;
        for _ in 0..2 {
            sim.seats[0].wheel = 1;
            climb(&mut sim);
            sim.frame();
            sim.seats[0].wheel = 0;
            sim.frame();
            sim.frame();
        }
        sim.until(1.0, &mut climb, &|_: &Sim| false);
        let got = sim.host.peers[0].notches - before;
        check.line(got == 2, &format!("{}: two turns of the wheel reach the server, each once: {}", what, got));
    }
    let prompts = (sim.seats[0].game.ride_prompts(), sim.seats[1].game.ride_prompts());
    check.line(prompts.0 == vec![("F", "Jump")] && prompts.1 == vec![("F", "Jump")], &format!("{}: in the air F is for jumping, from both seats: {:?}", what, prompts));
    // the first turn, to fly back
    let mut turn = |sim: &mut Sim| hold(sim, 0, 0, 60.0, heading + PI - 0.02, 125.0);
    if bad {
        sim.until(6.0, &mut turn, &|_: &Sim| false);
        sim.cut(0);
        sim.until(GONE_SECONDS, &mut turn, &|_: &Sim| false);
        sim.join(0);
        sim.until(3.0, &mut turn, &|_: &Sim| false);
    }
    sim.until(90.0, &mut turn, &|s: &Sim| {
        let (_b, _p, hd) = plane_of(&s.host, 0).bank_pitch_heading();
        wrap(hd - heading - PI).abs() < 0.1 && along_of(&s.host, 0, &af) < -1100.0 - STRIP
    });
    // the second, to come in
    let mut come = |sim: &mut Sim| {
        let side = side_of(&sim.host, 0, &af);
        hold(sim, 0, 0, 45.0, heading - (0.006 * side).max(-0.5).min(0.5), 120.0)
    };
    sim.until(90.0, &mut come, &|s: &Sim| {
        let (_b, _p, hd) = plane_of(&s.host, 0).bank_pitch_heading();
        wrap(hd - heading).abs() < 0.15 && along_of(&s.host, 0, &af) > -STRIP - 800.0 && side_of(&s.host, 0, &af).abs() < 25.0
    });
    // down, as stepcheck's Script::Final flies it
    let mut land = |sim: &mut Sim| {
        let plane = plane_of(&sim.host, 0);
        let rd = plane.readouts();
        let (_bank, _pitch, hd) = plane.bank_pitch_heading();
        // (aimed well onto the strip: short of it are trees)
        let to_go = -STRIP + 170.0 - along_of(&sim.host, 0, &af);
        let side = side_of(&sim.host, 0, &af);
        let want = (to_go * 0.065).max(0.0).min(50.0);
        let mut y = (-0.33 + (want - rd.altitude_agl) * 0.04).max(-0.6).min(0.3);
        let mut keys = 0;
        if rd.ias_kmh > 118.0 {
            keys |= KEY_CTRL;
        } else if rd.ias_kmh < 102.0 {
            keys |= KEY_THRUST;
        }
        if rd.altitude_agl < 5.0 {
            y = -0.06;
            keys = KEY_CTRL;
        }
        if rd.on_ground {
            y = 0.6;
            keys = KEY_CTRL;
            if rd.pitch_deg > 6.0 {
                keys |= KEY_FIRE;
            }
        }
        let to = heading - (0.01 * side).max(-0.4).min(0.4);
        let x = if rd.on_ground { 0.0 } else { (1.5 * wrap(to - hd)).max(-0.4).min(0.4) };
        sim.seats[0].keys = keys;
        stick(&mut sim.seats[0], x, y);
    };
    let down = sim.until(120.0, &mut land, &|s: &Sim| s.host.crafts[0].wreck || s.host.crafts[0].ride.slow());
    sim.seats[0].keys = 0;
    sim.run(2.0);
    let ride = sim.host.crafts[0].ride;
    check.line(down && !sim.host.crafts[0].wreck && ride.slow(), &format!("{}: a turn, another, and a landing: it stands {:.0} m along the runway, {:.0} m beside it, crashed {}", what, along_of(&sim.host, 0, &af), side_of(&sim.host, 0, &af), sim.host.crafts[0].wreck));
    // what the client had is what the stand-in has
    sim.host.loses = 0;
    sim.run(2.0);
    let settled = sim.counts(0);
    sim.run(3.0);
    let now = sim.counts(0);
    let here = sim.led(0).ride.map(|r| r.bytes());
    check.line(now.0 > settled.0 + 60 && now.1 == settled.1 && here.is_some(), &format!("{}: at the end every Ride is what was flown here, to the bit: {} held against it, {} not", what, now.0 - settled.0, now.1 - settled.1));
    if bad {
        check.line(now.0 - quiet.0 > 600, &format!("{}: {} of the server's Rides held against one's own, {} corrections on the way", what, now.0 - quiet.0, now.1 - quiet.1));
    } else {
        check.line(now.0 - quiet.0 > 1500 && now.1 == quiet.1, &format!("{}: not one correction on the way: {} Rides held against one's own, {} corrections, worst {:.2} units", what, now.0 - quiet.0, now.1 - quiet.1, sim.led(0).worst));
    }
    // (both get out beside it)
    for p in [1, 0] {
        sim.press(p, KEY_F, 0.1);
        sim.run(1.5);
    }
    let out = sim.seats.iter().all(|s| !s.game.aboard()) && sim.host.peers.iter().all(|q| q.seat.is_none());
    check.line(out && sim.led(0).placed && sim.led(0).feet.place() == sim.host.peers[0].feet.place(), &format!("{}: stopped, F gets out, and one stands where the server has it", what));
    check.line(sim.wrong == 0, &format!("{}: {} messages not understood", what, sim.wrong));
}

// Metres along the runway from its middle, the way it is taken off, and to the right of its axis.
fn along_of(h: &Host, c: usize, af: &Airfield) -> f32 {
    let at = match &h.crafts[c].ride {
        Ride::Air(r) => fleetair::air_of(r).at,
        _ => unreachable!(),
    };
    (((at[0] - af.cx) * af.dx + (at[1] - af.cy) * af.dy) / GU) as f32
}

fn side_of(h: &Host, c: usize, af: &Airfield) -> f32 {
    let at = match &h.crafts[c].ride {
        Ride::Air(r) => fleetair::air_of(r).at,
        _ => unreachable!(),
    };
    ((-(at[0] - af.cx) * af.dy + (at[1] - af.cy) * af.dx) / GU) as f32
}

// ---------------------------------------------------------------- jumps

// Three in an An-2 high over the airfield: one pulls the parachute, one leaves it to the device, the pilot jumps last; then one who goes out
// too low. On a slow line, or a bad one that also breaks in a fall.
fn jumps(check: &mut Check, bad: bool) {
    let what = if bad { "jumps, a bad line" } else { "jumps" };
    let (mut sim, field) = sim_of(3, &[0, 0, 0]);
    for p in 0..3 {
        sim.press(p, KEY_F, 0.1);
        sim.run(1.0);
    }
    let seats: Vec<Option<(usize, u8)>> = sim.host.peers.iter().map(|q| q.seat).collect();
    check.line(seats == vec![Some((0, 0)), Some((0, 1)), Some((0, 2))], &format!("{}: three board: {:?}", what, seats));
    let af = field.af;
    let along = (af.dy).atan2(af.dx);
    sim.put_craft(0, af.cx, af.cy, along, 400.0, 38.0);
    sim.run(2.0);
    if bad {
        sim.host.loses = 5;
    }
    let start: Vec<(u32, u32)> = (0..3).map(|p| sim.counts(p)).collect();
    // one holds F half a second
    sim.seats[1].keys |= KEY_F;
    sim.run(0.25);
    let half = sim.seats[1].game.flight.as_ref().map_or(0.0, |f| f.jump_progress());
    let early = sim.host.peers[1].dive.is_some();
    sim.run(0.6);
    sim.seats[1].keys = 0;
    sim.run(0.5);
    check.line(half > 0.2 && half < 0.8 && !early, &format!("{}: F held half a second: the bar at {:.2} after a quarter, and nothing before it is full", what, half));
    check.line(sim.host.peers[1].dive.is_some() && sim.led(1).in_air() && sim.seats[1].game.dive.is_some() && !sim.seats[1].game.aboard(), &format!("{}: then one is out, and falls here as on the server", what));
    // a tap is no jump
    sim.press(2, KEY_F, 0.2);
    sim.run(0.5);
    check.line(sim.host.peers[2].seat.is_some(), &format!("{}: a tap of F leaves one aboard", what));
    // in the air neither E nor a blow
    sim.seats[1].keys = KEY_E;
    sim.seats[1].buttons = BUTTON_LEFT;
    sim.run(0.5);
    sim.seats[1].keys = 0;
    sim.seats[1].buttons = 0;
    // Space opens the parachute
    sim.run(1.0);
    let shut = sim.host.peers[1].dive.map_or(true, |d| d.dive().state == skydive::FALLS);
    sim.press(1, KEY_FIRE, 0.1);
    sim.run(1.0);
    let opened = sim.host.peers[1].dive.map_or(false, |d| d.dive().state != skydive::FALLS);
    let high = sim.host.peers[1].feet.place()[2] - sim.host.world.footing(sim.host.peers[1].feet.place()[0], sim.host.peers[1].feet.place()[1]);
    check.line(shut && opened && high / GU > 200.0, &format!("{}: Space opens the parachute, {:.0} m up", what, high / GU));
    // the second leaves it to the device
    sim.press(2, KEY_F, 0.8);
    sim.run(1.0);
    let out = sim.host.peers[2].dive.is_some();
    if bad {
        sim.run(2.0);
        sim.cut(2);
        sim.run(GONE_SECONDS);
        sim.join(2);
        sim.run(1.0);
        check.line(sim.led(2).in_air() && sim.seats[2].game.dive.is_some(), &format!("{}: after a break of five seconds in free fall one falls on", what));
    }
    let auto = sim.until(20.0, &mut |_: &mut Sim| {}, &|s: &Sim| s.host.peers[2].dive.map_or(false, |d| d.dive().state != skydive::FALLS));
    check.line(out && auto, &format!("{}: untouched, the parachute opens by itself", what));
    // the pilot jumps too, and the aircraft goes on alone
    sim.press(0, KEY_F, 0.8);
    sim.run(1.5);
    check.line(sim.host.peers[0].dive.is_some() && sim.led(0).in_air() && sim.host.crafts[0].seats.iter().all(|w| *w == 0), &format!("{}: the pilot jumps from the stick", what));
    // everybody comes down
    let all = sim.until(120.0, &mut |_: &mut Sim| {}, &|s: &Sim| s.host.peers.iter().all(|q| q.landed == 1));
    sim.host.loses = 0;
    sim.run(3.0);
    for p in 0..3 {
        let q = &sim.host.peers[p];
        let (checked, corrected) = (sim.counts(p).0 - start[p].0, sim.counts(p).1 - start[p].1);
        let g = &sim.seats[p].game;
        let landed = all && !sim.led(p).in_air() && g.dive.is_none() && g.landed.is_some() && sim.led(p).feet.place() == q.feet.place() && q.killed == 0;
        check.line(landed, &format!("{}: player {} is down, stands where the server has it, and a canopy lies there", what, p + 1));
        let least = if p == 0 { 100 } else { 200 };
        if bad {
            check.line(checked > least, &format!("{}: player {}: {} Rides of the fall held against one's own, {} corrections", what, p + 1, checked, corrected));
        } else {
            check.line(checked > least && corrected == 0, &format!("{}: player {}: every Ride of the fall as fallen here: {} held against it, {} not", what, p + 1, checked, corrected));
        }
    }
    let struck: u32 = sim.host.peers.iter().map(|q| q.struck).sum();
    let asked: usize = sim.host.peers.iter().map(|q| q.asked.len()).sum();
    check.line(struck == 0 && asked == 0, &format!("{}: E and the button in the air: {} blows and {} other wishes reach the server", what, struck, asked));
    check.line(sim.wrong == 0, &format!("{}: {} messages not understood", what, sim.wrong));
}

// Out too low: carried off.
fn too_low(check: &mut Check) {
    let (mut sim, field) = sim_of(2, &[0, 0]);
    for p in 0..2 {
        sim.press(p, KEY_F, 0.1);
        sim.run(1.0);
    }
    let af = field.af;
    sim.put_craft(0, af.cx, af.cy, (af.dy).atan2(af.dx), 24.0, 36.0);
    sim.run(1.0);
    sim.press(1, KEY_F, 0.8);
    sim.run(6.0);
    let q = &sim.host.peers[1];
    let told = sim.seats[1].notices.iter().any(|n| n.starts_with("You fell too hard"));
    let g = &sim.seats[1].game;
    check.line(q.killed == 1 && told && !sim.led(1).in_air() && g.dive.is_none() && !g.aboard() && sim.led(1).feet.place() == q.feet.place(), &format!("too low: the server carries the one off ({} times), who is told why and stands where it says", q.killed));
    // the aircraft with its pilot flies on alone: nothing is at the stick, and it goes into the ground in the end
    let pilot_stays = sim.host.peers[0].seat.is_some() || sim.host.peers[0].crashed == 1;
    check.line(pilot_stays, "too low: the pilot's seat is as it was");
}

// The server has it otherwise: it takes inputs for nothing, falls behind or leaps ahead, so that the two come down at different inputs, and a
// crash.
fn wrong(check: &mut Check) {
    for late in [true, false] {
        let what = if late { "down here first" } else { "down there first" };
        let (mut sim, field) = sim_of(1, &[0]);
        sim.press(0, KEY_F, 0.1);
        sim.run(1.0);
        let af = field.af;
        sim.put_craft(0, af.cx, af.cy, (af.dy).atan2(af.dx), 220.0, 36.0);
        sim.run(1.0);
        sim.press(0, KEY_F, 0.8);
        // to the last metres under the canopy
        let low = if late { 6.0 } else { 14.0 };
        let near = sim.until(120.0, &mut |_: &mut Sim| {}, &|s: &Sim| {
            let f = s.host.peers[0].feet.place();
            s.host.peers[0].dive.is_some() && f[2] - s.host.world.footing(f[0], f[1]) < low * GU
        });
        let before = sim.counts(0);
        if late {
            // (the server falls behind: 40 inputs never reach it, fewer than the client keeps, so one is down here before it says a word again)
            sim.host.peers[0].drops = 40;
            let here = sim.until(30.0, &mut |_: &mut Sim| {}, &|s: &Sim| !s.led(0).in_air());
            let back = sim.until(5.0, &mut |_: &mut Sim| {}, &|s: &Sim| s.led(0).in_air() && s.seats[0].game.dive.is_some() && s.host.peers[0].dive.is_some());
            check.line(here && back, &format!("{}: the server has one in the air still, and so one falls on", what));
        } else {
            // (the server is down all at once, and says so while one is well up here still)
            sim.host.peers[0].leap = 150;
            let there = sim.until(30.0, &mut |_: &mut Sim| {}, &|s: &Sim| s.host.peers[0].landed == 1);
            sim.run(0.5);
            check.line(there && !sim.led(0).in_air() && sim.seats[0].game.dive.is_none() && sim.led(0).feet.place() == sim.host.peers[0].feet.place(), &format!("{}: down here too as soon as one is told", what));
        }
        sim.until(30.0, &mut |_: &mut Sim| {}, &|s: &Sim| s.host.peers[0].landed == 1);
        sim.run(3.0);
        let q = &sim.host.peers[0];
        let after = sim.counts(0);
        check.line(near && q.landed == 1 && !sim.led(0).in_air() && sim.seats[0].game.dive.is_none() && sim.led(0).feet.place() == q.feet.place() && after.1 > before.1 && sim.seats[0].game.landed.is_some(), &format!("{}: put right: {} corrections, and one stands where the server has it, the canopy laid: {}", what, after.1 - before.1, sim.seats[0].game.landed.is_some()));
        sim.press(0, KEY_UP, 1.0);
        sim.run(2.0);
        let still = sim.counts(0).1;
        sim.press(0, KEY_UP, 1.0);
        sim.run(2.0);
        check.line(sim.counts(0).1 == still && sim.led(0).feet.place() == sim.host.peers[0].feet.place(), &format!("{}: and walks on from there as the server does", what));
    }
    // an input that the server takes for nothing, at the stick and in the air
    let (mut sim, field) = sim_of(1, &[0]);
    sim.press(0, KEY_F, 0.1);
    sim.run(1.0);
    let af = field.af;
    sim.put_craft(0, af.cx, af.cy, (af.dy).atan2(af.dx), 300.0, 38.0);
    sim.run(1.0);
    let before = sim.counts(0).1;
    sim.host.peers[0].deaf = 20;
    sim.press(0, KEY_RIGHT, 1.0);
    sim.run(2.0);
    let mid = sim.counts(0);
    sim.run(2.0);
    check.line(mid.1 > before && sim.counts(0).1 == mid.1 && sim.counts(0).0 > mid.0 + 30, &format!("at the stick: inputs that the server took otherwise are put right: {} corrections, then none", mid.1 - before));
    sim.press(0, KEY_F, 0.8);
    sim.run(1.0);
    let before = sim.counts(0).1;
    sim.host.peers[0].deaf = 20;
    sim.press(0, KEY_UP, 1.0);
    sim.run(2.0);
    let mid = sim.counts(0);
    sim.run(2.0);
    check.line(sim.led(0).in_air() && mid.1 > before && sim.counts(0).1 == mid.1 && sim.counts(0).0 > mid.0 + 30 && sim.led(0).off_air > 0, &format!("in the air: the same: {} corrections, then none", mid.1 - before));
    // a crash carries everybody off
    let (mut sim, _field) = sim_of(2, &[0, 0]);
    for p in 0..2 {
        sim.press(p, KEY_F, 0.1);
        sim.run(1.0);
    }
    sim.host.crash(0);
    sim.run(2.0);
    for p in 0..2 {
        let told = sim.seats[p].notices.iter().any(|n| n.starts_with("The aircraft came down hard"));
        let g = &sim.seats[p].game;
        check.line(told && !g.aboard() && g.dive.is_none() && !sim.led(p).in_air() && sim.led(p).feet.place() == sim.host.peers[p].feet.place(), &format!("a crash: player {} is out of it, told why, and stands where the server says", p + 1));
    }
}

// ---------------------------------------------------------------- the helicopter, its stick handed over

fn handover(check: &mut Check, bad: bool) {
    let what = if bad { "hand-over, a bad line" } else { "hand-over" };
    let (mut sim, field) = sim_of(2, &[1, 1]);
    for p in 0..2 {
        sim.press(p, KEY_F, 0.1);
        sim.run(1.0);
    }
    let seats = (sim.host.peers[0].seat, sim.host.peers[1].seat);
    check.line(seats == (Some((1, 0)), Some((1, 1))), &format!("{}: two board the helicopter: {:?}", what, seats));
    let af = field.af;
    sim.put_craft(1, af.cx, af.cy, (af.dy).atan2(af.dx), 500.0, 5.0);
    sim.run(1.0);
    if bad {
        sim.host.loses = 5;
    }
    let start = sim.counts(1);
    let taken = sim.seats[1].game.ride_prompts();
    check.line(taken == vec![("F", "Jump")], &format!("{}: while somebody flies it the passenger is offered the jump only: {:?}", what, taken));
    sim.press(0, KEY_F, 0.8);
    sim.run(1.0);
    let offered = sim.seats[1].game.ride_prompts();
    check.line(offered == vec![("R", "Take the stick"), ("F", "Jump")], &format!("{}: the pilot has jumped, and R is offered: {:?}", what, offered));
    sim.press(1, KEY_R, 0.5);
    sim.run(1.0);
    check.line(sim.host.peers[1].seat == Some((1, 0)) && sim.led(1).at_stick(), &format!("{}: R takes the stick in the air", what));
    sim.press(1, KEY_UP, 1.0);
    sim.press(1, KEY_Q, 1.0);
    sim.press(1, KEY_THRUST, 1.0);
    sim.run(3.0);
    sim.host.loses = 0;
    sim.run(2.0);
    let settled = sim.counts(1);
    sim.run(2.0);
    let now = sim.counts(1);
    check.line(now.0 > settled.0 + 40 && now.1 == settled.1, &format!("{}: and flies it: {} Rides as flown here, {} not", what, now.0 - settled.0, now.1 - settled.1));
    if !bad {
        check.line(now.0 > start.0 + 200 && now.1 == start.1, &format!("{}: not one correction since it was taken: {} Rides, {} corrections", what, now.0 - start.0, now.1 - start.1));
    }
    sim.press(1, KEY_F, 0.8);
    let all = sim.until(150.0, &mut |_: &mut Sim| {}, &|s: &Sim| s.host.peers.iter().all(|q| q.landed == 1));
    sim.run(3.0);
    let both = (0..2).all(|p| !sim.led(p).in_air() && sim.led(p).feet.place() == sim.host.peers[p].feet.place() && sim.seats[p].game.landed.is_some());
    check.line(all && both, &format!("{}: then both are down", what));
    check.line(sim.wrong == 0, &format!("{}: {} messages not understood", what, sim.wrong));
}

pub fn run(only: Option<&String>) {
    let mut check = Check::new();
    let want = |name: &str| only.map_or(true, |o| o == name);
    if want("keys") {
        keys_check(&mut check);
    }
    if want("circuit") {
        circuit(&mut check, false);
    }
    if want("circuit-bad") {
        circuit(&mut check, true);
    }
    if want("jumps") {
        jumps(&mut check, false);
        jumps(&mut check, true);
        too_low(&mut check);
    }
    if want("wrong") {
        wrong(&mut check);
    }
    if want("handover") {
        handover(&mut check, false);
        handover(&mut check, true);
    }
    check.end();
}
