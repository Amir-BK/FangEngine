// Cars and bicycles through the server (docs/design/vehicles.md, "The wiring"; tools/check-together.sh). A driver goes ahead of the server
// by worldlib's own step (fleet.rs) on the inputs that are not answered yet, each with the turn it was pressed in, and every Ride of the
// server's is held against what it had itself after the same input. Four players, each with a world of its own: one that drives, one that
// rides with it and then drives, one that looks on and walks about, and one on a bicycle. The lane: `come` (ladder.rs), `rides-carry` puts
// them beside a car and a bicycle of a town in the save, and `rides` on a server that is started with it.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use fangnet::{Socket, State};
use netplay::{Player, Session, Stage};
use wire_rs::ask::{self, Ask};
use wire_rs::tell::{self, Roll, Tell};
use worldlib::character::{Character, BODY_RADIUS};
use worldlib::fleet::{self, Home, Ride, Stand, BIKE, CAR, DOWN, GONE, LIES_LEFT, LIES_RIGHT, ROLLS, STANDS};
use worldlib::game::SEEDS;
use worldlib::led::Led;
use worldlib::obstacle::{Obstacle, KIND_CAR};
use worldlib::ride::BRAKE;
use worldlib::walker::{self, Feet, Press};
use worldlib::world::World;

use crate::ladder::{end, players, put_in};
use crate::{horde, way, Check, Dice, Pipe, VIEW};

const STEP: f64 = 1.0 / 30.0;
const KEPT_MOST: usize = 60; // as led.rs: with so many unanswered it waits
const PEDALS: [u8; 6] = [255, 255, 255, 255, 128, 0];
const WHEELS: [u8; 7] = [128, 128, 128, 255, 0, 180, 70];

// An input that is not answered yet, and where it left its player: on foot, or what it drives.
struct Kept {
    seq: u32,
    press: Press,
    turn: u8,
    foot: Option<Feet>,
    bits: Option<Vec<u8>>,
}

struct Rider {
    name: String,
    key: Vec<u8>,
    socket: Option<Socket>,
    up: Pipe,
    down: Pipe,
    world: World,
    body: Character,
    near: Vec<Obstacle>,
    session: Session, // the hello, and what keeps the world: netplay's own
    led: Led,         // (it asks for one; this player's figure is below)
    placed: bool,
    feet: Feet,
    turn: u8,
    id: u32,  // the record it sits in, 0: on foot
    seat: u8, // ... and its place there
    seq: u32,
    kept: VecDeque<Kept>,
    last: (u32, Option<Feet>, Option<Vec<u8>>), // the input answered last, and where it had left its player here
    base: Option<(u32, Ride)>,                  // the server's ride after that input
    ride: Option<Ride>,                         // and where it is after all that is sent
    fell: Option<u32>,                          // the input that it came off with
    since: f64,
    queue: u32,
    press: Press,
    way: VecDeque<(f64, f64)>,
    dice_drives: bool,
    left: u32,
    lies: bool, // its inputs carry another turn than its own, and it knows that they count as nothing
    // what it has heard, and what it has found
    records: HashMap<u32, (Stand, Vec<u16>)>,
    seats: Vec<(u8, u32, u8)>,               // every Seated
    heard: Vec<(u32, u8, Vec<u16>)>,         // every Stands: number, how, who sits where
    rides: HashMap<u32, Vec<u8>>,            // every Ride by its step
    then: Option<(u32, Press)>,              // the keys that it presses from the input after that one on
    on_foot: Vec<(u32, [f64; 3])>,           // where the server has had it on foot, by the last input that it had used then
    owns: HashMap<u32, [u64; 3]>,            // where it has been told it is, by the step
    rolls: HashMap<(u32, u32), Roll>,        // by the step and the vehicle
    went: f64,                               // how far what it drives has gone as the server has it
    at: Option<(f64, f64)>,                  // (where it was at the last Ride)
    checked: u32,                            // Rides held against its own,
    wrong: u32,                              // ... and those that were others,
    walked: u32,                             // Nows on foot held against its own,
    strayed: u32,                            // ... and those that were others,
    let_go: u32,                             // of both, those right after the server had to let inputs go
    full: f64,
    fixes: Vec<String>,
}

fn at_of(s: &Stand) -> (f64, f64, f64) {
    (f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle))
}

fn home_of(kind: u8, area_x: u16, area_y: u16, n: u16) -> Home {
    Home { kind: kind, cx: area_x as i32 - 32768, cy: area_y as i32 - 32768, n: n }
}

// x, y and speed of a ride.
// How far apart two states of a ride are.
fn gone(a: &Ride, b: &Ride) -> f64 {
    let (p, q) = (of(a), of(b));
    (q.0 - p.0).hypot(q.1 - p.1)
}

fn of(ride: &Ride) -> (f64, f64, f64) {
    let s = fleet::stands(ride, &Home { kind: 0, cx: 0, cy: 0, n: 0 }, [0; 3]);
    let (x, y, _) = at_of(&s);
    (x, y, (fleet::rolls(ride).speed as f64 - 32768.0) / 8.0)
}

fn keys(ahead: u8, aside: u8, held: u16, yaw: u16) -> Press {
    Press { ahead: ahead, aside: aside, held: held, yaw: yaw, pitch: 16384 }
}

fn new_world() -> World {
    let mut world = World::for_many(SEEDS[walker::SEED], VIEW);
    world.pictures = false;
    walker::dress(&mut world);
    world.set_fleet(true);
    world
}

impl Rider {
    fn new(name: &str, key: Vec<u8>, stamp: u32) -> Rider {
        let player = Player { name: name.to_string(), word: String::new(), key: key.clone(), looks: Vec::new() };
        Rider { name: name.to_string(), key: key, socket: None, up: Pipe::new(), down: Pipe::new(), world: new_world(), body: Character::new(), near: Vec::new(), session: Session::new(player, stamp), led: Led::new(), placed: false, feet: Feet::nowhere(), turn: 0, id: 0, seat: 0, seq: 0, kept: VecDeque::new(), last: (0, None, None), base: None, ride: None, fell: None, since: 0.0, queue: 0, press: keys(128, 128, 0, 0), way: VecDeque::new(), dice_drives: false, left: 0, lies: false, records: HashMap::new(), seats: Vec::new(), heard: Vec::new(), rides: HashMap::new(), then: None, on_foot: Vec::new(), owns: HashMap::new(), rolls: HashMap::new(), went: 0.0, at: None, checked: 0, wrong: 0, walked: 0, strayed: 0, let_go: 0, full: -100.0, fixes: Vec::new() }
    }

    // A line is opened: everything that is of the line begins anew, as in a game that has lost its line.
    fn join(&mut self, url: &str, word: &str, stamp: u32) {
        let player = Player { name: self.name.clone(), word: word.to_string(), key: self.key.clone(), looks: Vec::new() };
        self.session = Session::new(player, stamp);
        self.socket = Socket::open(url).ok();
        self.up = Pipe::new();
        self.down = Pipe::new();
        self.placed = false;
        self.turn = 0;
        self.id = 0;
        self.seat = 0;
        self.seq = 0;
        self.kept.clear();
        self.last = (0, None, None);
        self.base = None;
        self.ride = None;
        self.fell = None;
        self.way.clear();
        self.dice_drives = false;
        self.press = keys(128, 128, 0, self.press.yaw);
    }

    fn cut(&mut self) {
        self.socket = None;
        self.up = Pipe::new();
        self.down = Pipe::new();
    }

    // Is that input one of those that a fall takes?
    fn is_down(&self, seq: u32) -> bool {
        self.fell.map_or(false, |f| seq > f && seq - f <= DOWN as u32)
    }

    fn counts(&self, seq: u32, turn: u8, press: &Press) -> Press {
        if turn == self.turn && !self.is_down(seq) {
            *press
        } else {
            fleet::still(press)
        }
    }

    fn walk(&mut self, press: &Press) {
        let c = self.feet.chunk();
        self.world.settle(c[0], c[1], walker::NEAR);
        walker::walk(&self.world, &mut self.body, &mut self.feet, press, &mut self.near);
    }

    fn roll(&mut self, ride: &mut Ride, press: &Press) -> fleet::Went {
        let c = ride.chunk();
        self.world.settle(c[0], c[1], walker::NEAR);
        fleet::step(&mut self.world, ride, Some(press), &mut self.near)
    }

    // What is not answered yet, from where the server has it.
    fn again(&mut self) {
        if self.id == 0 {
            if !self.placed {
                return;
            }
            for i in 0..self.kept.len() {
                let (seq, turn, press) = (self.kept[i].seq, self.kept[i].turn, self.kept[i].press);
                let press = self.counts(seq, turn, &press);
                self.walk(&press);
                self.kept[i].foot = Some(self.feet);
            }
            return;
        }
        let (from, mut ride) = match self.base {
            Some(b) if self.seat == 0 => b,
            _ => return,
        };
        if self.fell.map_or(false, |f| f > from) {
            self.fell = None;
        }
        for i in 0..self.kept.len() {
            let (seq, turn, press) = (self.kept[i].seq, self.kept[i].turn, self.kept[i].press);
            if seq <= from || self.fell.map_or(false, |f| seq > f) {
                continue;
            }
            let press = self.counts(seq, turn, &press);
            if self.roll(&mut ride, &press).fell {
                self.fell = Some(seq);
            }
            self.kept[i].bits = Some(ride.bytes());
        }
        self.ride = Some(ride);
    }

    // One input: taken here, and sent.
    fn tick(&mut self, now: f64, late: f64) {
        if self.kept.len() >= KEPT_MOST {
            return;
        }
        self.seq += 1;
        let seq = self.seq;
        if let Some((_, next)) = self.then.filter(|t| seq > t.0) {
            self.press = next;
            self.then = None;
        }
        let press = self.press;
        let turn = if self.lies { self.turn.wrapping_add(1) } else { self.turn };
        let counted = self.counts(seq, turn, &press);
        let (mut foot, mut bits) = (None, None);
        if self.id == 0 {
            if self.placed {
                self.walk(&counted);
                foot = Some(self.feet);
            }
        } else if self.seat == 0 && self.fell.map_or(true, |f| seq <= f) {
            if let Some(mut ride) = self.ride {
                if self.roll(&mut ride, &counted).fell {
                    self.fell = Some(seq);
                }
                self.ride = Some(ride);
                bits = Some(ride.bytes());
            }
        }
        self.kept.push_back(Kept { seq: seq, press: press, turn: turn, foot: foot, bits: bits });
        self.up.put(now, late, ask::write(&Ask::Step { seq: seq, ahead: press.ahead, aside: press.aside, held: press.held, yaw: press.yaw, pitch: press.pitch, turn: turn }));
    }

    fn differs(&mut self, now: f64, what: String) {
        if now - self.full < 1.0 {
            self.let_go += 1;
        }
        if self.fixes.len() < 8 {
            self.fixes.push(format!("{} at {:.2} s: {}", self.name, now, what));
        }
    }

    fn hear(&mut self, now: f64, m: &[u8]) {
        match tell::read(m) {
            Some(Tell::Now { step, answered, waiting, own, .. }) => {
                self.session.stage = Stage::Here;
                self.queue = if waiting == 0 { 0 } else { self.queue + 1 };
                let feet = Feet { x: own.x, y: own.y, z: own.z, road: own.road, depth: own.depth, yaw: own.yaw, speed: own.speed, aside: own.aside, legs: own.legs, state: own.state };
                self.owns.insert(step, [own.x, own.y, own.z]);
                while self.kept.front().map_or(false, |k| k.seq <= answered) {
                    let k = self.kept.pop_front().unwrap();
                    self.last = (k.seq, k.foot, k.bits);
                }
                let here = if self.last.0 == answered { self.last.1 } else { None };
                self.last = (answered, Some(feet), if self.last.0 == answered { self.last.2.take() } else { None });
                if self.id == 0 {
                    self.on_foot.push((answered, feet.place()));
                }
                if self.id != 0 {
                    self.feet = feet;
                } else if !self.placed {
                    self.placed = true;
                    self.feet = feet;
                    self.again();
                } else if let Some(here) = here {
                    self.walked += 1;
                    if here != feet {
                        self.strayed += 1;
                        let (a, b) = (here.place(), feet.place());
                        self.differs(now, format!("on foot, {:.1} units off", (a[0] - b[0]).hypot(a[1] - b[1])));
                        self.feet = feet;
                        self.again();
                    }
                }
            }
            Some(Tell::Seated { turn, id, place }) => {
                self.seats.push((turn, id, place));
                self.turn = turn;
                if id == 0 {
                    self.id = 0;
                    self.seat = 0;
                    self.placed = false;
                } else {
                    // (the keys that one walked up with are let go when one hears that one is in)
                    if self.id == 0 {
                        self.way.clear();
                        self.press = keys(128, 128, 0, self.press.yaw);
                    }
                    self.id = id;
                    self.seat = place;
                    self.fell = None;
                }
                self.ride = None;
                self.base = None;
                self.at = None;
            }
            Some(Tell::Ride { step, answered, id, kind, bits }) => {
                self.rides.insert(step, bits.clone());
                if id != self.id || self.seat != 0 {
                    return;
                }
                let server = match Ride::from_bytes(kind, &bits) {
                    Some(r) => r,
                    None => return self.differs(now, String::from("bits that are no state")),
                };
                if self.last.0 == answered {
                    if let Some(mine) = self.last.2.take() {
                        self.checked += 1;
                        if mine != bits {
                            self.wrong += 1;
                            let (a, b) = (Ride::from_bytes(kind, &mine).map_or((0.0, 0.0, 0.0), |r| of(&r)), of(&server));
                            self.differs(now, format!("at the wheel, {:.1} units and {:.1} of speed off", (a.0 - b.0).hypot(a.1 - b.1), a.2 - b.2));
                        }
                        self.last.2 = Some(bits.clone());
                    }
                }
                let (x, y, _) = of(&server);
                if let Some(was) = self.at {
                    self.went += (x - was.0).hypot(y - was.1);
                }
                self.at = Some((x, y));
                self.base = Some((answered, server));
                self.again();
            }
            Some(Tell::Rolls { step, list }) => {
                for r in list {
                    self.rolls.insert((step, r.id), r);
                }
            }
            Some(t) => {
                if let Tell::Stands { id, kind, area_x, area_y, n, how, x, y, angle, style, look, paint, z, pitch, roll, ref seats } = t {
                    self.heard.push((id, how, seats.clone()));
                    if how == GONE {
                        self.records.remove(&id);
                    } else {
                        let stand = Stand { home: home_of(kind, area_x, area_y, n), how: how, x: x, y: y, angle: angle, style: style, look: look, paint: paint, z: z, pitch: pitch, roll: roll };
                        self.records.insert(id, (stand, seats.clone()));
                    }
                }
                let moved = matches!(t, Tell::Moved { .. });
                let stands = matches!(t, Tell::Stands { .. } | Tell::Door { .. });
                if !self.session.hear(m, &mut self.led, &mut self.world, &mut self.body) {
                    self.fixes.push(String::from("a message that is not understood"));
                }
                if moved {
                    self.placed = false;
                }
                // (what is solid may be another now: walked, or driven, again)
                if stands {
                    if self.id == 0 {
                        if let Some(f) = self.last.1 {
                            if self.placed {
                                self.feet = f;
                            }
                        }
                    }
                    self.again();
                }
            }
            None => self.fixes.push(String::from("a message that is not understood")),
        }
    }

    // Would these keys, held for so many steps, run into something or throw the rider? And where does that end?
    fn foresee(&mut self, press: &Press, steps: u32) -> Option<(bool, bool, Ride)> {
        let mut ride = self.ride?;
        let (mut bumps, mut falls) = (false, false);
        for _ in 0..steps {
            let went = self.roll(&mut ride, press);
            bumps = bumps || went.bump > 0.0;
            falls = falls || went.fell;
        }
        Some((bumps, falls, ride))
    }

    // Does the rider come off within seven seconds after `first` for so many inputs, and `then` from there on?
    fn falls_after(&mut self, first: &Press, inputs: u32, then: &Press) -> bool {
        let mut ride = match self.ride {
            Some(r) => r,
            None => return false,
        };
        for t in 0..inputs + 450 {
            if self.roll(&mut ride, if t < inputs { first } else { then }).fell {
                return true;
            }
        }
        false
    }

    // By dice, but not into what it can see: it has the same world and the same step.
    fn choose(&mut self, dice: &mut Dice) {
        let held = if self.id != 0 && self.ride.map_or(false, |r| r.kind() == BIKE) { [0, 0, 0, 0, walker::SPRINT, 0] } else { [0, 0, 0, 0, 0, BRAKE] };
        for _ in 0..12 {
            let press = keys(PEDALS[dice.below(6) as usize], WHEELS[dice.below(7) as usize], held[dice.below(6) as usize], self.press.yaw);
            let steps = 20 + dice.below(40);
            match self.foresee(&press, steps + 30) {
                Some((false, false, end)) if self.ride.map_or(false, |r| gone(&r, &end) > 30.0) => {
                    self.press = press;
                    self.left = steps;
                    return;
                }
                _ => {}
            }
        }
        self.press = self.way_out(60);
        self.left = 30;
    }

    // The pedal and wheel that take it the farthest in `steps`: without running into anything if there is such a way, else whichever moves
    // it (a car that has been braked into a wall runs into it whatever one presses first). Never one that throws the rider off.
    fn way_out(&mut self, steps: u32) -> Press {
        let yaw = self.press.yaw;
        let mut best = (-1.0, keys(128, 128, BRAKE, yaw));
        for pedal in [255u8, 0] {
            for wheel in [128u8, 255, 0, 180, 70] {
                let press = keys(pedal, wheel, 0, yaw);
                if let Some((bumps, false, end)) = self.foresee(&press, steps) {
                    let far = self.ride.map_or(0.0, |r| gone(&r, &end));
                    let worth = if !bumps && far > 60.0 { far + 1000000.0 } else { far };
                    if worth > best.0 {
                        best = (worth, press);
                    }
                }
            }
        }
        best.1
    }

    fn steer(&mut self, dice: &mut Dice) {
        if self.dice_drives {
            if self.id == 0 || self.ride.is_none() {
                return;
            }
            if self.left == 0 {
                self.choose(dice);
            }
            self.left = self.left.saturating_sub(1);
            return;
        }
        if self.way.is_empty() || self.id != 0 || !self.placed {
            return;
        }
        let p = self.feet.place();
        while self.way.len() > 1 && (self.way[0].0 - p[0]).hypot(self.way[0].1 - p[1]) < 14.0 {
            self.way.pop_front();
        }
        let (x, y) = self.way[0];
        let far = (x - p[0]).hypot(y - p[1]);
        if far > 6.0 {
            let yaw = (-(x - p[0])).atan2(-(y - p[1])) as f32;
            self.press = keys(if self.way.len() > 6 || far > 40.0 { 255 } else { 150 }, 128, 0, walker::turn_of(yaw));
        } else {
            self.way.clear();
            self.press = keys(128, 128, 0, self.press.yaw);
        }
    }

    fn go(&mut self, now: f64, dt: f64, dice: &mut Dice, delay: f64, jitter: f64) {
        let late = |dice: &mut Dice| (delay + jitter * ((dice.below(2001) as f64) / 1000.0 - 1.0)) / 1000.0;
        let mut state = State::Closed;
        if let Some(s) = self.socket.as_mut() {
            state = s.state();
            if state == State::Open && self.session.stage == Stage::Away {
                self.session.greet();
            }
            while let Some(m) = s.next() {
                self.down.put(now, late(dice), m);
            }
        }
        if self.kept.len() >= 12 {
            self.full = now;
        }
        while let Some(m) = self.down.get(now) {
            self.hear(now, &m);
        }
        let here = self.session.stage == Stage::Here;
        if here {
            let mut eyes = vec![self.feet.chunk()];
            if let Some(r) = self.ride.as_ref() {
                eyes.extend(fleet::chunks_soon(r));
            }
            self.world.set_eyes(&eyes);
            // (as led.rs: when the server has inputs waiting all the time, this clock goes a little slower)
            self.since = (self.since + dt * if self.queue >= 15 { 0.95 } else { 1.0 }).min(5.0 * STEP);
            while self.since >= STEP {
                self.since -= STEP;
                self.steer(dice);
                let late = late(dice);
                self.tick(now, late);
            }
        }
        for m in self.session.post() {
            self.up.put(now, late(dice), m);
        }
        if state == State::Open {
            if let Some(s) = self.socket.as_mut() {
                while let Some(m) = self.up.get(now) {
                    s.send(&m);
                }
            }
        }
    }

    // The way, of sixteen, in which it can walk the farthest from where it stands.
    fn open_way(&mut self) -> u16 {
        let p = self.feet.place();
        let c = self.feet.chunk();
        self.world.settle(c[0], c[1], walker::NEAR);
        let mut best = (0.0, 0u16);
        for k in 0..16u16 {
            let yaw = k * 4096;
            let a = walker::angle_of(yaw) as f64;
            // (from a little ahead on: one may stand against something, and can still walk away from it)
            let from = (p[0] - a.sin() * 8.0, p[1] - a.cos() * 8.0);
            let mut far = 0.0;
            while far < 200.0 && free(&self.world, from, (p[0] - a.sin() * (far + 20.0), p[1] - a.cos() * (far + 20.0)), &mut self.near) {
                far += 20.0;
            }
            if far > best.0 {
                best = (far, yaw);
            }
        }
        best.1
    }

    // Is its figure where it may get into that vehicle from?
    fn reaches(&mut self, stand: &Stand) -> bool {
        let c = self.feet.chunk();
        self.world.settle(c[0], c[1], walker::NEAR);
        fleet::reaches(&self.world, &self.feet, stand, &mut self.near)
    }

    // The car's box in this world, where the record stands, if it stands.
    fn box_of(&mut self, id: u32) -> Option<Obstacle> {
        let (stand, _) = self.records.get(&id)?.clone();
        let (x, y, _) = at_of(&stand);
        self.world.settle((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, walker::NEAR);
        self.world.obstacles_near(x, y, 1.0, &mut self.near);
        self.near.iter().find(|o| o.kind == KIND_CAR && o.x.to_bits() == stand.x && o.y.to_bits() == stand.y).copied()
    }
}

// How far inside a box a point is (negative: outside), by the nearest side.
fn inside(o: &Obstacle, x: f64, y: f64) -> f64 {
    let (dx, dy) = (x - o.x, y - o.y);
    (o.hu - (dx * o.ux + dy * o.uy).abs()).min(o.hv - (dy * o.ux - dx * o.uy).abs())
}

struct Run {
    riders: Vec<Rider>,
    dice: Dice,
    from: Instant,
    last: f64,
    delay: f64,
    jitter: f64,
    url: String,
    word: String,
    stamp: u32,
}

impl Run {
    fn now(&self) -> f64 {
        self.from.elapsed().as_secs_f64()
    }

    fn frame(&mut self) {
        std::thread::sleep(Duration::from_millis(8));
        let now = self.now();
        let dt = (now - self.last).min(0.1);
        self.last = now;
        for r in self.riders.iter_mut() {
            r.go(now, dt, &mut self.dice, self.delay, self.jitter);
        }
    }

    fn run(&mut self, seconds: f64) {
        let end = self.now() + seconds;
        while self.now() < end {
            self.frame();
        }
    }

    // Until it holds, `most` seconds at the longest.
    fn until(&mut self, most: f64, f: impl Fn(&Run) -> bool) -> bool {
        let end = self.now() + most;
        while self.now() < end {
            if f(self) {
                return true;
            }
            self.frame();
        }
        f(self)
    }

    fn join(&mut self, k: usize) {
        let (url, word, stamp) = (self.url.clone(), self.word.clone(), self.stamp);
        self.riders[k].join(&url, &word, stamp);
    }

    fn say(&mut self, k: usize, a: Ask) {
        let now = self.now();
        let late = self.delay / 1000.0;
        self.riders[k].up.put(now, late, ask::write(&a));
    }

    fn board(&mut self, k: usize, id: u32, place: u8) {
        self.say(k, Ask::Board { kind: 0, area_x: 0, area_y: 0, n: 0, id: id, place: place });
    }

    fn board_home(&mut self, k: usize, h: Home, place: u8) {
        self.say(k, Ask::Board { kind: h.kind, area_x: (h.cx + 32768) as u16, area_y: (h.cy + 32768) as u16, n: h.n, id: 0, place: place });
    }

    // How fast (in 8ths of a unit a second) by the latest Rolls of it that the player has heard.
    fn heard_pace(&self, k: usize, id: u32) -> Option<i32> {
        self.riders[k].rolls.iter().filter(|r| r.0 .1 == id).max_by_key(|r| r.0 .0).map(|r| (r.1.speed as i32 - 32768).abs())
    }

    // The player walks to there.
    fn walk_to(&mut self, k: usize, to: (f64, f64), most: f64) -> bool {
        let from = self.riders[k].feet.place();
        let r = &mut self.riders[k];
        r.world.settle((from[0] / 1000.0).floor() as i32, (from[1] / 1000.0).floor() as i32, 3);
        r.way = way(&r.world, from, to).unwrap_or_else(|| VecDeque::from([to]));
        r.way.push_back(to);
        self.until(most, |s| s.riders[k].way.is_empty())
    }

    // It walks up to the vehicle until it reaches it. (A Stands of one in use says where it was when somebody last got in or out: of one
    // that `driver` sits in, the driver knows better.)
    fn walk_up(&mut self, k: usize, id: u32, driver: Option<usize>) -> bool {
        let mut stand = match self.riders[k].records.get(&id) {
            Some(r) => r.0,
            None => return false,
        };
        if let Some(ride) = driver.and_then(|d| self.riders[d].ride) {
            stand = Stand { how: ROLLS, ..fleet::stands(&ride, &stand.home, [stand.style, stand.look, stand.paint]) };
        }
        if self.riders[k].reaches(&stand) {
            return true;
        }
        let (x, y, angle) = at_of(&stand);
        let ride = {
            let r = &mut self.riders[k];
            r.world.settle((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, walker::NEAR);
            fleet::starts(&r.world, &stand)
        };
        let beside = {
            let r = &mut self.riders[k];
            fleet::beside(&r.world, &ride, 0, true, &mut r.near)
        };
        let to = beside.map_or((x - angle.sin() * 40.0, y + angle.cos() * 40.0), |f| (f.place()[0], f.place()[1]));
        // (a way round a wall or a tree may end short of it at the first try)
        for _ in 0..3 {
            self.walk_to(k, to, 20.0);
            self.run(0.5);
            if self.riders[k].reaches(&stand) {
                return true;
            }
        }
        false
    }

    // What it drives comes to stand, and it gets out. (Leave at speed is refused, so asked again.)
    fn get_out(&mut self, k: usize) -> bool {
        self.riders[k].dice_drives = false;
        self.riders[k].press = keys(128, 128, BRAKE, self.riders[k].press.yaw);
        self.until(8.0, |s| s.riders[k].ride.map_or(true, |r| of(&r).2 == 0.0));
        self.run(0.4);
        self.say(k, Ask::Leave);
        let out = self.until(3.0, |s| s.riders[k].id == 0 && s.riders[k].placed);
        self.riders[k].press = keys(128, 128, 0, self.riders[k].press.yaw);
        out
    }
}

fn lines_of(r: &Rider) -> String {
    r.fixes.iter().map(|f| format!("     {}\n", f)).collect()
}

// What a driver's own prediction was worth: no Ride other than its own but where the server had let inputs go.
fn judged(check: &mut Check, r: &Rider, least: u32, what: &str) {
    let ok = r.checked >= least && r.wrong + r.strayed <= r.let_go;
    check.timed(ok, &format!("{}: of {} Rides {} were others than its own, on foot {} of {} ({} of them after the server let inputs go)", what, r.checked, r.wrong, r.strayed, r.walked, r.let_go));
    print!("{}", lines_of(r));
}

// ---- where the players are put

// The car or bicycle of the seed's that will do for the lane, near a town's middle.
struct Spot {
    home: Home,
    stand: Stand,
}

// Is the way from a to b free of everything that stops a walker?
fn free(world: &World, a: (f64, f64), b: (f64, f64), near: &mut Vec<Obstacle>) -> bool {
    let n = ((b.0 - a.0).hypot(b.1 - a.1) / 8.0).ceil() as u32 + 1;
    let mut z = world.footing(a.0, a.1);
    for i in 0..n + 1 {
        let t = i as f64 / n as f64;
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let nz = world.stand(x, y, z);
        let (mut px, mut py) = (x, y);
        if (nz - z).abs() > 14.0 || world.water_over(x, y) > 0.0 || world.house_surface(x, y, nz).is_some() || world.collide_circle(&mut px, &mut py, BODY_RADIUS + 2.0, nz, near) {
            return false;
        }
        z = nz;
    }
    true
}

// How far it gets straight ahead with the pedal down for two seconds and the brake then, without running into anything. (With its own box
// out of the way, as when somebody has got in.)
fn runway(world: &mut World, stand: &Stand, near: &mut Vec<Obstacle>) -> f64 {
    let (x, y, _) = at_of(stand);
    let c = [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32];
    world.fleet_put(1, &Stand { how: ROLLS, ..*stand });
    world.settle(c[0], c[1], walker::NEAR);
    let mut ride = fleet::starts(world, stand);
    let mut bumped = false;
    for t in 0..150 {
        let press = if t < 60 { keys(255, 128, 0, 0) } else { keys(128, 128, BRAKE, 0) };
        let went = fleet::step(world, &mut ride, Some(&press), near);
        bumped = bumped || went.bump > 0.0 || went.fell;
    }
    world.fleet_put(1, &Stand { how: GONE, ..*stand });
    world.settle(c[0], c[1], walker::NEAR);
    let (ex, ey, _) = of(&ride);
    if bumped { 0.0 } else { (ex - x).hypot(ey - y) }
}

struct Places {
    car: Spot,
    bike: Spot,
    spots: [(f64, f64, f64); 4],
}

// A car with room to drive off, to stand beside and to walk across its place, and a bicycle not far from it.
fn find_places(world: &mut World) -> Option<Places> {
    let mut near: Vec<Obstacle> = Vec::new();
    for town in horde::middles(world).iter().take(8) {
        let (tx, ty) = ((town.0 / 1000.0).floor() as i32, (town.1 / 1000.0).floor() as i32);
        let mut eyes = Vec::new();
        for dy in -4..5 {
            for dx in -4..5 {
                eyes.push([tx + dx, ty + dy]);
            }
        }
        world.set_eyes(&eyes);
        for e in eyes.iter() {
            world.settle(e[0], e[1], walker::NEAR);
        }
        for e in eyes.iter().filter(|e| (e[0] - tx).abs() <= 3 && (e[1] - ty).abs() <= 3) {
            for n in 0..24u16 {
                let home = Home { kind: CAR, cx: e[0], cy: e[1], n: n };
                let stand = match fleet::seeded(world, &home) {
                    Some(s) => s,
                    None => continue,
                };
                if runway(world, &stand, &mut near) < 250.0 {
                    continue;
                }
                let (x, y, angle) = at_of(&stand);
                let ride = fleet::starts(world, &stand);
                // (beside the two front doors, and farther out on the driver's side, from where one walks up to it)
                let (door, other) = match (fleet::beside(world, &ride, 0, true, &mut near), fleet::beside(world, &ride, 1, true, &mut near)) {
                    (Some(a), Some(b)) => (a, b),
                    _ => continue,
                };
                if !fleet::reaches(world, &door, &stand, &mut near) || !fleet::reaches(world, &other, &stand, &mut near) {
                    continue;
                }
                let (d, o) = (door.place(), other.place());
                let out = (d[0] - x, d[1] - y);
                let long = out.0.hypot(out.1);
                if long > 90.0 || (o[0] - x).hypot(o[1] - y) > 90.0 {
                    continue;
                }
                let away = (d[0] + out.0 / long * 90.0, d[1] + out.1 / long * 90.0);
                if !free(world, away, (d[0], d[1]), &mut near) {
                    continue;
                }
                // (across the car's place, sideways, when it has gone: looked at with it rolling)
                let side = (-angle.sin(), angle.cos());
                world.fleet_put(1, &Stand { how: ROLLS, ..stand });
                world.settle(e[0], e[1], walker::NEAR);
                let mut across = None;
                for s in [1.0, -1.0] {
                    let a = (x + side.0 * 120.0 * s, y + side.1 * 120.0 * s);
                    let b = (x - side.0 * 120.0 * s, y - side.1 * 120.0 * s);
                    if free(world, a, b, &mut near) && across.is_none() && (a.0 - away.0).hypot(a.1 - away.1) > 60.0 {
                        across = Some(a);
                    }
                }
                world.fleet_put(1, &Stand { how: GONE, ..stand });
                world.settle(e[0], e[1], walker::NEAR);
                let across = match across {
                    Some(a) => a,
                    None => continue,
                };
                let bike = match find_bike(world, &eyes, (x, y), &mut near) {
                    Some(b) => b,
                    None => continue,
                };
                let ride = fleet::starts(world, &bike.stand);
                let rider = match fleet::beside(world, &ride, 0, true, &mut near) {
                    Some(f) if fleet::reaches(world, &f, &bike.stand, &mut near) => f.place(),
                    _ => continue,
                };
                let spots = [(away.0, away.1, world.footing(away.0, away.1)), (o[0], o[1], o[2]), (across.0, across.1, world.footing(across.0, across.1)), (rider[0], rider[1], rider[2])];
                return Some(Places { car: Spot { home: home, stand: stand }, bike: bike, spots: spots });
            }
        }
    }
    None
}

fn find_bike(world: &mut World, eyes: &[[i32; 2]], by: (f64, f64), near: &mut Vec<Obstacle>) -> Option<Spot> {
    let mut best: Option<(f64, Spot)> = None;
    for e in eyes.iter() {
        for n in 0..24u16 {
            let home = Home { kind: BIKE, cx: e[0], cy: e[1], n: n };
            let stand = match fleet::seeded(world, &home) {
                Some(s) => s,
                None => continue,
            };
            let (x, y, _) = at_of(&stand);
            let d = (x - by.0).hypot(y - by.1);
            if d < 100.0 || d > 2000.0 || best.as_ref().map_or(false, |b| b.0 <= d) {
                continue;
            }
            let ride = fleet::starts(world, &stand);
            let spot = match fleet::beside(world, &ride, 0, true, near) {
                Some(f) => f,
                None => continue,
            };
            if fleet::reaches(world, &spot, &stand, near) && runway(world, &stand, near) > 150.0 {
                best = Some((d, Spot { home: home, stand: stand }));
            }
        }
    }
    best.map(|b| b.1)
}

fn line_of(h: &Home) -> String {
    format!("{} {} {} {}", h.kind, h.cx, h.cy, h.n)
}

fn home_in(line: &str) -> Home {
    let w: Vec<i32> = line.split(' ').map(|n| n.parse().unwrap()).collect();
    Home { kind: w[0] as u8, cx: w[1], cy: w[2], n: w[3] as u16 }
}

// Puts the four who have come where the lane begins, in the save.
pub fn carry(mut world: World, save: &str, kept: &str) {
    let mut check = Check::new();
    let mut moved = 0;
    if let Some(p) = find_places(&mut world) {
        moved = put_in(save, kept, &p.spots);
        std::fs::write(format!("{}.rides", kept), format!("{}\n{}\n", line_of(&p.car.home), line_of(&p.bike.home))).unwrap();
        let (x, y, _) = at_of(&p.car.stand);
        println!("     a car at {:.0} {:.0}, a bicycle {:.0} m from it", x, y, {
            let (bx, by, _) = at_of(&p.bike.stand);
            (bx - x).hypot(by - y) * 0.03
        });
    }
    check.line(moved == 4, &format!("{} of them are put beside a car and a bicycle of a town in the save", moved));
    end(&check);
}

// ---- the lane

const A: usize = 0; // drives
const B: usize = 1; // rides with it, then drives
const C: usize = 2; // looks on
const D: usize = 3; // on a bicycle

fn feet_off(r: &Rider, from: [f64; 3]) -> f64 {
    let p = r.feet.place();
    (p[0] - from[0]).hypot(p[1] - from[1])
}

// Every Roll that one has heard of a vehicle against the Ride of the same step that its driver got.
fn rolls_agree(on: &Rider, driver: &Rider, id: u32) -> (u32, u32) {
    let (mut matched, mut others) = (0, 0);
    for ((step, v), r) in on.rolls.iter() {
        if *v != id {
            continue;
        }
        if let Some(ride) = driver.rides.get(step).and_then(|b| Ride::from_bytes(CAR, b)) {
            let w = fleet::rolls(&ride);
            matched += 1;
            if (r.x, r.y, r.z, r.angle, r.pitch, r.roll, r.steer, r.speed) != (w.x, w.y, w.z, w.yaw, w.pitch, w.roll, w.wheel, w.speed) {
                others += 1;
            }
        }
    }
    (matched, others)
}

// One who rides along is where the seat is, by the driver's Ride of the same step.
fn goes_along(world: &World, rider: &Rider, driver: &Rider, place: u8) -> (u32, u32) {
    let (mut matched, mut others) = (0, 0);
    for (step, at) in rider.owns.iter() {
        if let Some(ride) = driver.rides.get(step).and_then(|b| Ride::from_bytes(CAR, b)) {
            let f = fleet::seat(world, &ride, place);
            matched += 1;
            others += (*at != [f.x, f.y, f.z]) as u32;
        }
    }
    (matched, others)
}

// Has one heard of these seats, in this order (with others in between)?
fn in_order(r: &Rider, id: u32, seats: &[[u16; 2]]) -> usize {
    let mut n = 0;
    for h in r.heard.iter().filter(|h| h.0 == id) {
        if n < seats.len() && h.2.len() >= 2 && h.2[0] == seats[n][0] && h.2[1] == seats[n][1] {
            n += 1;
        }
    }
    n
}

pub fn run(world: World, stamp: u32, url: &str, word: &str, kept: &str, delay: f64, jitter: f64) {
    let mut check = Check::new();
    drop(world);
    let folk = players(kept);
    let text = std::fs::read_to_string(format!("{}.rides", kept)).unwrap();
    let homes: Vec<Home> = text.lines().map(home_in).collect();
    let (car, bike) = (homes[0], homes[1]);
    let riders: Vec<Rider> = folk.iter().enumerate().map(|(k, f)| Rider::new(&format!("L{}", k), f.0.clone(), stamp)).collect();
    let mut s = Run { riders: riders, dice: Dice { s: 9 }, from: Instant::now(), last: 0.0, delay: delay, jitter: jitter, url: url.to_string(), word: word.to_string(), stamp: stamp };
    for k in 0..4 {
        s.join(k);
    }
    let came = s.until(30.0, |s| s.riders.iter().all(|r| r.placed));
    s.run(1.0);
    check.line(came, "four come back, beside a car and a bicycle");
    if !came {
        return end(&check);
    }
    let stand = fleet::seeded(&mut s.riders[A].world, &car).unwrap();
    let (cx, cy, _) = at_of(&stand);
    let who: Vec<u16> = s.riders.iter().map(|r| r.session.who).collect();

    // W held while walking up to the car and getting in
    let yaw = {
        let p = s.riders[A].feet.place();
        walker::turn_of((-(cx - p[0])).atan2(-(cy - p[1])) as f32)
    };
    s.riders[A].press = keys(255, 128, 0, yaw);
    let until = s.now() + 6.0;
    while s.now() < until && !s.riders[A].reaches(&stand) {
        s.frame();
    }
    // (a little on, against the car: the server is some inputs behind)
    s.run(0.4);
    let sent = s.riders[A].seq;
    s.board_home(A, car, 255);
    let got_in = s.until(4.0, |s| s.riders[A].id != 0);
    let old = s.riders[A].seq - sent;
    s.riders[A].press = keys(128, 128, 0, yaw);
    s.run(1.5);
    let id = s.riders[A].id;
    let still = s.riders[A].rides.values().filter_map(|b| Ride::from_bytes(CAR, b)).map(|r| of(&r)).filter(|r| r.0 != cx || r.1 != cy || r.2 != 0.0).count();
    let told = s.riders[A].rides.len();
    check.line(got_in && s.riders[A].seat == 0 && old >= 3 && told > 10 && still == 0, &format!("W held up to the car and into it: {} inputs of the old turn after Board, and in {} of {} Rides the car had moved", old, still, told));
    check.timed(s.riders[A].wrong + s.riders[A].strayed <= s.riders[A].let_go, &format!("and nothing was corrected ({} at the wheel, {} on foot)", s.riders[A].wrong, s.riders[A].strayed));
    if !got_in {
        print!("{}", lines_of(&s.riders[A]));
        return end(&check);
    }

    // a second one into the same car, who goes along
    s.board(B, id, 255);
    let in_too = s.until(5.0, |s| s.riders[B].id != 0);
    check.line(in_too && s.riders[B].id == id && s.riders[B].seat == 1, "a second one gets into the same car, into the place beside the driver");
    s.riders[B].rides.clear();
    s.riders[B].owns.clear();
    s.riders[A].press = keys(255, 128, 0, yaw);
    s.run(2.0);
    s.riders[A].press = keys(128, 128, BRAKE, yaw);
    s.run(3.0);
    let went = s.riders[A].went;
    let (matched, others) = goes_along(&s.riders[B].world, &s.riders[B], &s.riders[A], 1);
    check.line(went > 150.0 && matched > 30 && others == 0, &format!("and goes along: {:.0} m, its place in {} reports was the seat's but {} times", went * 0.03, matched, others));

    // the car has gone: one walks through where it stood
    let from = s.riders[C].feet.place();
    let through = (2.0 * cx - from[0], 2.0 * cy - from[1]);
    s.riders[C].way = VecDeque::from([through]);
    let mut least = 1.0e9f64;
    let until = s.now() + 8.0;
    while s.now() < until && !s.riders[C].way.is_empty() {
        s.frame();
        let p = s.riders[C].feet.place();
        least = least.min((p[0] - cx).hypot(p[1] - cy));
    }
    s.run(1.0);
    check.line(least < 12.0 && feet_off(&s.riders[C], from) > 180.0, &format!("another walks through where it had stood ({:.1} units from its middle)", least));

    // the gate: through the town by dice, a car and a bicycle at once
    s.board_home(D, bike, 255);
    let on = s.until(5.0, |s| s.riders[D].id != 0);
    let pedals = s.riders[D].id;
    check.line(on, "one gets onto a bicycle");
    for k in [A, D] {
        let r = &mut s.riders[k];
        r.checked = 0;
        r.went = 0.0;
        r.at = None;
        r.left = 0;
        r.dice_drives = true;
    }
    let (mut riding, mut again) = (0.0, 0);
    let until = s.now() + 62.0;
    while s.now() < until {
        let before = s.now();
        s.frame();
        if s.riders[D].id != 0 {
            riding += s.now() - before;
        } else if s.riders[D].placed && again < 3 && pedals != 0 {
            // (thrown off: onto it again)
            again += 1;
            s.riders[D].dice_drives = false;
            s.run(2.0);
            if s.walk_up(D, pedals, None) {
                s.board(D, pedals, 255);
                s.until(3.0, |s| s.riders[D].id != 0);
            }
            s.riders[D].dice_drives = true;
        }
    }
    let car_went = s.riders[A].went;
    check.line(car_went > 3000.0, &format!("a car goes by dice through the town for 60 s: {:.0} m", car_went * 0.03));
    judged(&mut check, &s.riders[A], 500, "the gate, in a car");
    check.line(riding > 40.0 && s.riders[D].went > 1500.0, &format!("and a bicycle: {:.0} m in {:.0} s on it (thrown off {} times)", s.riders[D].went * 0.03, riding, again));
    judged(&mut check, &s.riders[D], 400, "the gate, on a bicycle");
    let (matched, others) = rolls_agree(&s.riders[C], &s.riders[A], id);
    check.line(matched > 200 && others == 0, &format!("one that looks on was told the car's Rolls: {} against the driver's Ride of the same step, {} of them other", matched, others));

    // the driver gets out, the other moves over and drives
    let out = s.get_out(A);
    check.line(out, "the driver gets out when the car stands");
    s.board(B, id, 0);
    let over = s.until(4.0, |s| s.riders[B].id == id && s.riders[B].seat == 0);
    s.riders[B].went = 0.0;
    s.riders[B].checked = 0;
    s.riders[B].at = None;
    s.riders[B].left = 0;
    s.riders[B].dice_drives = true;
    s.run(5.0);
    check.line(over && s.riders[B].went > 100.0 && s.riders[B].checked > 40, &format!("the other moves over to the wheel and drives it: {:.0} m", s.riders[B].went * 0.03));
    judged(&mut check, &s.riders[B], 40, "and as a driver");
    let order = [[who[A], 0], [who[A], who[B]], [0, who[B]], [who[B], 0]];
    let n = in_order(&s.riders[C], id, &order);
    check.line(n == order.len(), &format!("the one that looks on has heard who sits where, from the first to the last ({} of {} in their order)", n, order.len()));

    // nonsense and cheats, while it drives
    s.riders[B].dice_drives = false;
    s.riders[B].press = s.riders[B].way_out(90);
    s.run(1.0);
    let heard = s.riders[C].heard.len();
    let seated: Vec<usize> = s.riders.iter().map(|r| r.seats.len()).collect();
    let fast = s.riders[B].ride.map_or(0.0, |r| of(&r).2.abs());
    // Leave at speed; from far away; of homes that are none; on foot; while sitting elsewhere
    s.say(B, Ask::Leave);
    s.board(A, id, 255);
    s.board(A, 4000000, 255);
    s.say(A, Ask::Leave);
    let p = s.riders[A].feet.chunk();
    for h in [Home { kind: 7, cx: p[0], cy: p[1], n: 0 }, Home { kind: CAR, cx: p[0], cy: p[1], n: 500 }, Home { kind: BIKE, cx: p[0], cy: p[1], n: 5000 }, Home { kind: CAR, cx: 30000, cy: -30000, n: 0 }, car] {
        s.board_home(A, h, 255);
    }
    s.board(D, id, 255);
    s.run(0.3);
    // Steps of another turn: nothing pressed, on both sides
    s.riders[B].lies = true;
    s.run(1.5);
    let slower = s.riders[B].ride.map_or(0.0, |r| of(&r).2.abs());
    s.riders[B].lies = false;
    s.riders[B].press = keys(128, 128, BRAKE, yaw);
    // Board as fast as the line takes it: four frames a step are let through (gate's line), and one of them is the input
    let until = s.now() + 4.0;
    let (mut asked, mut due) = (0u32, s.now());
    let reports = s.riders[C].owns.len();
    while s.now() < until {
        while due < s.now() {
            s.board(C, id, 0);
            s.board_home(C, car, 255);
            s.board(C, id, 255);
            asked += 3;
            due += STEP;
        }
        s.frame();
    }
    s.run(1.0);
    // (and it is still on its line: a line that sends more is hung up on)
    let heeded = s.riders[C].owns.len() > reports + 40;
    let same = s.riders[C].heard.len() == heard && s.riders.iter().zip(seated.iter()).all(|(r, n)| r.seats.len() == *n);
    check.line(same && heeded && s.riders[B].id == id && s.riders[B].seat == 0, &format!("Leave at speed, Board from far away, of homes that are none and while sitting, {} times Board in 4 s: nothing changes", asked));
    check.line(fast > 100.0 && slower < fast, &format!("inputs of another turn press nothing: from {:.1} to {:.1} m/s", fast * 0.03, slower * 0.03));
    judged(&mut check, &s.riders[B], 80, "and the driver is where the server has it all the while");
    // of a place that is taken
    s.until(5.0, |s| s.riders[B].ride.map_or(false, |r| of(&r).2 == 0.0));
    s.run(0.5);
    let reached = s.walk_up(A, id, Some(B));
    let before = s.riders[A].seats.len();
    s.board(A, id, 0);
    s.run(1.0);
    let refused = s.riders[A].seats.len() == before && s.riders[A].id == 0;
    s.board(A, id, 255);
    let after = s.until(4.0, |s| s.riders[A].id == id && s.riders[A].seat == 1);
    check.line(reached && refused && after, &format!("a taken place is refused (and the free one beside it is not): {} {} {}", reached, refused, after));
    let out = s.get_out(A);
    check.line(out, "and it gets out again");

    // a car comes to rest on somebody: who has just got out beside it walks to where it will be
    let from = s.riders[B].ride.map_or((0.0, 0.0, 0.0), |r| of(&r));
    let mut plan = None;
    'spot: for held in [40u32, 60, 30, 80, 50, 20, 100, 70] {
        for gas in [255u8, 0] {
            for wheel in [128u8, 255, 0] {
                let mut ride = match s.riders[B].ride {
                    Some(r) => r,
                    None => break 'spot,
                };
                for t in 0..held + 150 {
                    let press = if t < held { keys(gas, wheel, 0, yaw) } else { keys(128, 128, BRAKE, yaw) };
                    s.riders[B].roll(&mut ride, &press);
                }
                let (ex, ey, v) = of(&ride);
                // (far enough that the one on foot is not where it is now)
                if v == 0.0 && (ex - from.0).hypot(ey - from.1) > 100.0 {
                    plan = Some(((ex, ey), gas, wheel, held));
                    break 'spot;
                }
            }
        }
    }
    let (to, gas, wheel, held) = match plan {
        Some(p) => p,
        None => {
            check.line(false, "there is a way for the car onto somebody");
            return end(&check);
        }
    };
    s.walk_to(A, to, 25.0);
    s.run(1.0);
    let stood = s.riders[A].feet.place();
    let strayed = s.riders[A].strayed;
    let n = s.riders[B].seq;
    s.riders[B].press = keys(gas, wheel, 0, yaw);
    s.riders[B].then = Some((n + held, keys(128, 128, BRAKE, yaw)));
    while s.riders[B].seq < n + held {
        s.frame();
    }
    let out = s.get_out(B);
    s.run(1.5);
    let pushed = feet_off(&s.riders[A], stood);
    let r = &mut s.riders[A];
    let p = r.feet.place();
    let deep = r.box_of(id).map(|o| inside(&o, p[0], p[1]));
    let how = r.records.get(&id).map(|r| r.0.how);
    check.line(out && how == Some(STANDS) && pushed > 3.0 && deep.map_or(false, |d| d <= -BODY_RADIUS * 0.5), &format!("a car comes to rest on somebody: it is pushed {:.0} units, and stands beside it", pushed));
    check.timed(s.riders[A].strayed == strayed, &format!("and both sides agree where ({} corrections)", s.riders[A].strayed - strayed));
    print!("{}", lines_of(&s.riders[A]));

    // and it is stopped by the car where it stands now
    let bx = s.riders[A].box_of(id);
    if let Some(o) = bx {
        let strayed = s.riders[A].strayed;
        let p = s.riders[A].feet.place();
        let yaw = walker::turn_of((-(o.x - p[0])).atan2(-(o.y - p[1])) as f32);
        s.riders[A].press = keys(255, 128, 0, yaw);
        let mut most = -1.0e9f64;
        let until = s.now() + 2.5;
        while s.now() < until {
            s.frame();
            let p = s.riders[A].feet.place();
            most = most.max(inside(&o, p[0], p[1]));
        }
        s.riders[A].press = keys(128, 128, 0, yaw);
        s.run(1.0);
        check.line(most < 0.0 && most > -3.0 * BODY_RADIUS, &format!("it walks at the car where it stands and is stopped ({:.1} units from its side)", -most));
        check.timed(s.riders[A].strayed == strayed, "without a correction");
    } else {
        check.line(false, "the car stands where it was left");
    }

    // the line breaks while driving
    let reached = s.walk_up(A, id, None);
    s.board(A, id, 255);
    let back = s.until(4.0, |s| s.riders[A].id == id && s.riders[A].seat == 0 && s.riders[A].ride.is_some());
    // where there is room for it, until the one that looks on hears it go: what one has gone ahead to says nothing of where the server is
    s.riders[B].rolls.clear();
    s.riders[A].press = s.riders[A].way_out(120);
    let driving = s.until(8.0, |s| s.heard_pace(B, id).map_or(false, |v| v > 480));
    s.riders[A].cut();
    s.riders[B].rolls.clear();
    s.run(6.0);
    // (the other one stands beside where it was left, and sees it go)
    let mut rolled: Vec<(u32, u32, u32, u16)> = s.riders[B].rolls.iter().filter(|r| r.0 .1 == id).map(|r| (r.0 .0, r.1.x, r.1.y, r.1.speed)).collect();
    rolled.sort_unstable();
    let stands = rolled.last().map_or(false, |r| r.3 == 32768);
    let went = rolled.first().map_or(false, |f| rolled.last().map_or(false, |l| (f.1, f.2) != (l.1, l.2)));
    let fastest = rolled.iter().map(|r| (r.3 as i32 - 32768).abs()).max().unwrap_or(0);
    check.line(reached && back && driving && went && stands, &format!("the line breaks at {:.1} m/s: the car rolls out and stands", fastest as f64 / 8.0 * 0.03));
    let seats_before = s.riders[A].seats.len();
    s.join(A);
    let told = s.until(6.0, |s| s.riders[A].placed || s.riders[A].id != 0);
    s.run(1.0);
    let seat = s.riders[A].seats.get(seats_before).copied();
    check.line(told && s.riders[A].id == id && s.riders[A].seat == 0 && seat == Some((1, id, 0)), &format!("back within 15 s it still sits in it, and is told so ({:?})", seat));
    s.riders[A].cut();
    let heard = s.riders[C].heard.len();
    s.run(17.0);
    let freed = s.riders[C].heard[heard..].iter().any(|h| h.0 == id && h.1 == STANDS && h.2.iter().all(|&w| w == 0));
    let seats_before = s.riders[A].seats.len();
    s.join(A);
    let came = s.until(20.0, |s| s.riders[A].placed);
    s.run(1.0);
    let r = &mut s.riders[A];
    let p = r.feet.place();
    let deep = r.box_of(id).map(|o| (inside(&o, p[0], p[1]), (p[0] - o.x).hypot(p[1] - o.y)));
    check.line(freed && came && r.id == 0 && r.seats.len() == seats_before && deep.map_or(false, |d| d.0 <= -BODY_RADIUS * 0.5 && d.1 < 150.0), &format!("after more than 15 s the seat is free and it stands beside the car ({:?})", deep));

    // a rider comes off
    s.riders[D].dice_drives = false;
    if s.riders[D].id == 0 && s.walk_up(D, pedals, None) {
        s.board(D, pedals, 255);
    }
    s.until(5.0, |s| s.riders[D].id != 0 && s.riders[D].ride.is_some());
    let mut fall = None;
    // (a bicycle is steered to a side or not at all: one turn for a while, then straight on)
    'tries: for _round in 0..20 {
        for inputs in [0u32, 8, 16, 24, 36, 50, 70, 100] {
            for side in [255u8, 0] {
                let first = keys(255, side, walker::SPRINT, yaw);
                let then = keys(255, 128, walker::SPRINT, yaw);
                if s.riders[D].falls_after(&first, inputs, &then) {
                    fall = Some((first, inputs, then));
                    break 'tries;
                }
            }
        }
        // (nothing to fall over from here: somewhere else)
        s.riders[D].left = 0;
        s.riders[D].dice_drives = true;
        s.run(3.0);
        s.riders[D].dice_drives = false;
    }
    let (press, inputs, then) = match fall {
        Some(p) => p,
        None => {
            check.line(false, "there is something to come off against");
            return end(&check);
        }
    };
    s.riders[D].strayed = 0;
    s.riders[D].wrong = 0;
    s.riders[D].let_go = 0;
    s.riders[D].fixes.clear();
    s.riders[D].press = press;
    s.riders[D].then = Some((s.riders[D].seq + inputs, then));
    let fell = s.until(20.0, |s| s.riders[D].fell.is_some());
    s.riders[D].then = None;
    let at = s.riders[D].fell.unwrap_or(0);
    // W stays held all the way
    s.riders[D].press = keys(255, 128, 0, press.yaw);
    let got_off = s.until(3.0, |s| s.riders[D].id == 0 && s.riders[D].placed);
    let how = s.riders[D].seats.last().copied();
    // (W towards somewhere free: it has just run into something)
    let open = s.riders[D].open_way();
    s.riders[D].press = keys(255, 128, 0, open);
    // (and once more when it is up again and the bicycle has come to rest, which may lie in that way)
    s.run(1.0);
    let open = s.riders[D].open_way();
    s.riders[D].press = keys(255, 128, 0, open);
    s.run(2.0);
    // as the server has had it: what one has gone ahead to itself says nothing of the inputs that the server has used
    let told: Vec<(u32, [f64; 3])> = s.riders[D].on_foot.iter().filter(|t| t.0 >= at).copied().collect();
    let off = |p: [f64; 3]| told.first().map_or(0.0, |f| (p[0] - f.1[0]).hypot(p[1] - f.1[1]));
    let down: Vec<f64> = told.iter().filter(|t| t.0 <= at + DOWN as u32).map(|t| off(t.1)).collect();
    let got_up = down.iter().fold(0.0f64, |a, &b| a.max(b));
    let moved = told.iter().fold(0.0f64, |a, t| a.max(off(t.1)));
    check.line(fell && got_off && how.map_or(false, |h| h.1 == 0 && h.2 == 1), &format!("a rider comes off a bicycle and is told that it is down ({:?})", how));
    // (it may be pushed a little off the bicycle that lies there)
    check.line(down.len() >= 3 && got_up < 12.0 && moved > 60.0, &format!("W held: it lies still for the {} inputs that it is down, and goes then ({:.0} units before, {:.0} in the end)", DOWN, got_up, moved));
    s.run(4.0);
    let lies = s.riders[C].records.get(&pedals).map_or(0, |r| r.0.how);
    check.line(lies == LIES_LEFT || lies == LIES_RIGHT, "and the bicycle lies");
    let r = &s.riders[D];
    check.timed(r.wrong + r.strayed <= r.let_go, &format!("and nothing is corrected because of it ({} at the wheel, {} on foot)", r.wrong, r.strayed));
    print!("{}", lines_of(r));
    end(&check);
}

