// Cars and bicycles through the server (docs/design/vehicles.md, "The wiring"; tools/check-together.sh). A driver goes ahead of the server
// as the game does, by worldlib's led.rs, and netplay says to the server what it presses and tells it what the server says: what is checked
// here is that code, with a world of each player's own and a clock of the check's. Four players: one that drives, one that rides with it and
// then drives, one that looks on and walks about, and one on a bicycle. The lane: `come` (ladder.rs), `rides-carry` puts them beside a car
// and a bicycle of a town in the save, and `rides` on a server that is started with it.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use fangnet::{Socket, State};
use netplay::{Player, Session, Stage};
use wire_rs::ask::{self, Ask};
use wire_rs::tell::{self, Roll, Tell};
use worldlib::cardrive::Way;
use worldlib::character::{Character, BODY_RADIUS};
use worldlib::fleet::{self, Home, Ride, Stand, BIKE, CAR, DOWN, GONE, HELD, LIES_LEFT, LIES_RIGHT, ROLLS, STANDS};
use worldlib::game::SEEDS;
use worldlib::led::{Led, Wish};
use worldlib::obstacle::{Obstacle, KIND_CAR};
use worldlib::ride::BRAKE;
use worldlib::walker::{self, Press};
use worldlib::world::World;

use crate::ladder::{end, players, put_in};
use crate::{horde, way, Check, Dice, Pipe, VIEW};

const STEP: f64 = 1.0 / 30.0;
const PEDALS: [u8; 6] = [255, 255, 255, 255, 128, 0];
const WHEELS: [u8; 7] = [128, 128, 128, 255, 0, 180, 70];

pub(crate) struct Rider {
    pub(crate) name: String,
    pub(crate) key: Vec<u8>,
    pub(crate) socket: Option<Socket>,
    pub(crate) up: Pipe,
    pub(crate) down: Pipe,
    pub(crate) world: World,
    pub(crate) body: Character,
    pub(crate) near: Vec<Obstacle>,
    pub(crate) session: Session, // netplay's own
    pub(crate) led: Led,         // and worldlib's: the figure, the vehicle, and what is not answered
    pub(crate) since: f64,
    pub(crate) press: Press,
    pub(crate) way: VecDeque<(f64, f64)>,
    pub(crate) dice_drives: bool,
    pub(crate) left: u32,
    // what it has heard, and what it has found
    pub(crate) records: HashMap<u32, (Stand, Vec<u16>)>,
    pub(crate) seats: Vec<(u8, u32, u8)>,               // every Seated
    pub(crate) heard: Vec<(u32, u8, Vec<u16>)>,         // every Stands: number, how, who sits where
    pub(crate) rides: HashMap<u32, Vec<u8>>,            // every Ride by its step
    pub(crate) then: Option<(u32, Press)>,              // the keys that it presses from the input after that one on
    pub(crate) on_foot: Vec<(u32, [f64; 3])>,           // where the server has had it on foot, by the last input that it had used then
    pub(crate) owns: HashMap<u32, [u64; 3]>,            // where it has been told it is, by the step
    pub(crate) rolls: HashMap<(u32, u32), Roll>,        // by the step and the vehicle
    pub(crate) went: f64,                               // how far what it drives has gone as the server has it
    pub(crate) at: Option<(f64, f64)>,                  // (where it was at the last Ride)
    pub(crate) let_go: u32,                             // of what was corrected, that right after the server had to let inputs go
    pub(crate) full: f64,
    pub(crate) fixes: Vec<String>,
    pub(crate) away: bool,    // its page is not shown: nothing is sent and nothing looked at, but the line is there
    pub(crate) foresaw: bool, // when the server said that it came off a bicycle, it had seen that itself already
    pub(crate) thuds: u32,    // how often it has heard a car knock a zombie down (Heard 5)
}

pub(crate) fn at_of(s: &Stand) -> (f64, f64, f64) {
    (f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle))
}

pub(crate) fn home_of(kind: u8, area_x: u16, area_y: u16, n: u16) -> Home {
    Home { kind: kind, cx: area_x as i32 - 32768, cy: area_y as i32 - 32768, n: n }
}

// x, y and speed of a ride.
// How far apart two states of a ride are.
fn gone(a: &Ride, b: &Ride) -> f64 {
    let (p, q) = (of(a), of(b));
    (q.0 - p.0).hypot(q.1 - p.1)
}

pub(crate) fn of(ride: &Ride) -> (f64, f64, f64) {
    let s = fleet::stands(ride, &Home { kind: 0, cx: 0, cy: 0, n: 0 }, [0; 3]);
    let (x, y, _) = at_of(&s);
    (x, y, (fleet::rolls(ride).speed as f64 - 32768.0) / 8.0)
}

pub(crate) fn keys(ahead: u8, aside: u8, held: u16, yaw: u16) -> Press {
    Press { ahead: ahead, aside: aside, held: held, yaw: yaw, pitch: 16384 }
}

pub(crate) fn new_world() -> World {
    let mut world = World::for_many(SEEDS[walker::SEED], VIEW);
    world.pictures = false;
    walker::dress(&mut world);
    world.set_fleet(true);
    world
}

impl Rider {
    pub(crate) fn new(name: &str, key: Vec<u8>, stamp: u32) -> Rider {
        let player = Player { name: name.to_string(), word: String::new(), key: key.clone(), looks: Vec::new() };
        Rider { name: name.to_string(), key: key, socket: None, up: Pipe::new(), down: Pipe::new(), world: new_world(), body: Character::new(), near: Vec::new(), session: Session::new(player, stamp), led: Led::new(), since: 0.0, press: keys(128, 128, 0, 0), way: VecDeque::new(), dice_drives: false, left: 0, records: HashMap::new(), seats: Vec::new(), heard: Vec::new(), rides: HashMap::new(), then: None, on_foot: Vec::new(), owns: HashMap::new(), rolls: HashMap::new(), went: 0.0, at: None, let_go: 0, full: -100.0, fixes: Vec::new(), away: false, foresaw: false, thuds: 0 }
    }

    // A line is opened: everything that is of the line begins anew, as in a game that has lost its line.
    pub(crate) fn join(&mut self, url: &str, word: &str, stamp: u32) {
        let player = Player { name: self.name.clone(), word: word.to_string(), key: self.key.clone(), looks: Vec::new() };
        self.session = Session::new(player, stamp);
        self.socket = Socket::open(url).ok();
        self.up = Pipe::new();
        self.down = Pipe::new();
        self.led.restart();
        self.way.clear();
        self.dice_drives = false;
        self.press = keys(128, 128, 0, self.press.yaw);
    }

    pub(crate) fn cut(&mut self) {
        self.socket = None;
        self.up = Pipe::new();
        self.down = Pipe::new();
    }

    // The record it sits in (0: on foot), and its place there.
    pub(crate) fn sits(&self) -> (u32, u8) {
        self.led.convoy.mine.map_or((0, 0), |m| (m.id, m.place))
    }

    // Its answers and Rides that were not what it had gone ahead to.
    fn wrong(&self) -> u32 {
        self.led.corrected
    }

    // One step of a vehicle, to see where keys would take it: as led.rs steps it, a car's own box not in its way while it waits (HELD), and
    // through what gives way.
    fn roll(&mut self, ride: &mut Ride, press: &Press) -> fleet::Went {
        let c = ride.chunk();
        self.world.settle(c[0], c[1], walker::NEAR);
        let own = self.led.convoy.mine.and_then(|m| self.world.fleet_own(m.id));
        fleet::step_on(&mut self.world, ride, Some(press), &mut Way::new(own), &mut self.near)
    }

    // What a message says is noted, and netplay does with it what a game does.
    fn hear(&mut self, now: f64, m: &[u8]) {
        match tell::read(m) {
            Some(Tell::Now { step, answered, own, .. }) => {
                self.owns.insert(step, [own.x, own.y, own.z]);
                if self.sits().0 == 0 {
                    self.on_foot.push((answered, [f64::from_bits(own.x), f64::from_bits(own.y), f64::from_bits(own.z)]));
                }
            }
            Some(Tell::Seated { turn, id, place }) => {
                self.seats.push((turn, id, place));
                // (the keys that one walked up with are let go when one hears that one is in)
                if id != 0 && self.sits().0 == 0 {
                    self.way.clear();
                    self.press = keys(128, 128, 0, self.press.yaw);
                }
                self.at = None;
                if id == 0 && place == 1 {
                    self.foresaw = self.led.fell().is_some();
                }
            }
            Some(Tell::Ride { step, id, kind, bits, .. }) => {
                self.rides.insert(step, bits.clone());
                if self.sits() == (id, 0) {
                    match Ride::from_bytes(kind, &bits) {
                        Some(server) => {
                            let (x, y, _) = of(&server);
                            if let Some(was) = self.at {
                                self.went += (x - was.0).hypot(y - was.1);
                            }
                            self.at = Some((x, y));
                        }
                        None => self.fixes.push(String::from("bits that are no state")),
                    }
                }
            }
            Some(Tell::Heard { what: 5, .. }) => self.thuds += 1,
            Some(Tell::Rolls { step, list }) => {
                for r in list {
                    self.rolls.insert((step, r.id), r);
                }
            }
            Some(Tell::Stands { id, kind, area_x, area_y, n, how, x, y, angle, style, look, paint, z, pitch, roll, seats }) => {
                self.heard.push((id, how, seats.clone()));
                if how == GONE {
                    self.records.remove(&id);
                } else {
                    let stand = Stand { home: home_of(kind, area_x, area_y, n), how: how, x: x, y: y, angle: angle, style: style, look: look, paint: paint, z: z, pitch: pitch, roll: roll };
                    self.records.insert(id, (stand, seats));
                }
            }
            Some(_) => {}
            None => self.fixes.push(String::from("a message that is not understood")),
        }
        let (wrong, wheel, worst) = (self.led.corrected, self.led.off_wheel, self.led.worst);
        self.led.worst = 0.0;
        if !self.session.hear(m, &mut self.led, &mut self.world, &mut self.body) {
            self.fixes.push(String::from("a message that is not understood"));
        }
        if self.led.corrected > wrong {
            if now - self.full < 1.0 {
                self.let_go += self.led.corrected - wrong;
            }
            if self.fixes.len() < 8 {
                let place = if self.led.off_wheel > wheel { "at the wheel" } else { "on foot" };
                self.fixes.push(format!("{} at {:.2} s: {}, {:.1} units off", self.name, now, place, self.led.worst));
            }
        }
        self.led.worst = self.led.worst.max(worst);
    }

    // Would these keys, held for so many steps, run into something or throw the rider? And where does that end?
    fn foresee(&mut self, press: &Press, steps: u32) -> Option<(bool, bool, Ride)> {
        let mut ride = self.led.ride?;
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
        let mut ride = match self.led.ride {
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
        let held = if self.sits().0 != 0 && self.led.ride.map_or(false, |r| r.kind() == BIKE) { [0, 0, 0, 0, walker::SPRINT, 0] } else { [0, 0, 0, 0, 0, BRAKE] };
        for _ in 0..12 {
            let press = keys(PEDALS[dice.below(6) as usize], WHEELS[dice.below(7) as usize], held[dice.below(6) as usize], self.press.yaw);
            let steps = 20 + dice.below(40);
            match self.foresee(&press, steps + 30) {
                Some((false, false, end)) if self.led.ride.map_or(false, |r| gone(&r, &end) > 30.0) => {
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
                    let far = self.led.ride.map_or(0.0, |r| gone(&r, &end));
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
            if self.sits().0 == 0 || self.led.ride.is_none() {
                return;
            }
            if self.left == 0 {
                self.choose(dice);
            }
            self.left = self.left.saturating_sub(1);
            return;
        }
        if self.way.is_empty() || self.sits().0 != 0 || !self.led.placed {
            return;
        }
        let p = self.led.feet.place();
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
        if self.away {
            return;
        }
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
        if self.led.waiting() >= 12 {
            self.full = now;
        }
        while let Some(m) = self.down.get(now) {
            self.hear(now, &m);
        }
        if self.session.stage == Stage::Here {
            let mut eyes = vec![self.led.feet.chunk()];
            if let Some(r) = self.led.ride.as_ref() {
                eyes.extend(fleet::chunks_soon(r));
            }
            self.world.set_eyes(&eyes);
            // (a clock of its own, one input at a time, so that the keys can change at a given input. As Led::advance: when the server has
            // inputs waiting all the time, it goes a little slower)
            self.since = (self.since + dt * if self.led.slow { 0.95 } else { 1.0 }).min(5.0 * STEP);
            while self.since >= STEP {
                self.since -= STEP;
                self.steer(dice);
                if let Some((_, next)) = self.then.filter(|t| self.led.seq() + 1 > t.0) {
                    self.press = next;
                    self.then = None;
                }
                self.led.input(&mut self.world, &mut self.body, &self.press);
            }
        }
        self.session.advance(&mut self.led, dt as f32);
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
        let p = self.led.feet.place();
        let c = self.led.feet.chunk();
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
    pub(crate) fn reaches(&mut self, stand: &Stand) -> bool {
        let c = self.led.feet.chunk();
        self.world.settle(c[0], c[1], walker::NEAR);
        fleet::reaches(&self.world, &self.led.feet, stand, &mut self.near)
    }

    // The car's box in this world, where the record stands, if it stands.
    pub(crate) fn box_of(&mut self, id: u32) -> Option<Obstacle> {
        let (stand, _) = self.records.get(&id)?.clone();
        let (x, y, _) = at_of(&stand);
        self.world.settle((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, walker::NEAR);
        self.world.obstacles_near(x, y, 1.0, &mut self.near);
        self.near.iter().find(|o| o.kind == KIND_CAR && o.x.to_bits() == stand.x && o.y.to_bits() == stand.y).copied()
    }
}

// How far inside a box a point is (negative: outside), by the nearest side.
pub(crate) fn inside(o: &Obstacle, x: f64, y: f64) -> f64 {
    let (dx, dy) = (x - o.x, y - o.y);
    (o.hu - (dx * o.ux + dy * o.uy).abs()).min(o.hv - (dy * o.ux - dx * o.uy).abs())
}

pub(crate) struct Run {
    pub(crate) riders: Vec<Rider>,
    pub(crate) dice: Dice,
    pub(crate) from: Instant,
    pub(crate) last: f64,
    pub(crate) delay: f64,
    pub(crate) jitter: f64,
    pub(crate) url: String,
    pub(crate) word: String,
    pub(crate) stamp: u32,
}

impl Run {
    pub(crate) fn now(&self) -> f64 {
        self.from.elapsed().as_secs_f64()
    }

    pub(crate) fn frame(&mut self) {
        std::thread::sleep(Duration::from_millis(8));
        let now = self.now();
        let dt = (now - self.last).min(0.1);
        self.last = now;
        for r in self.riders.iter_mut() {
            r.go(now, dt, &mut self.dice, self.delay, self.jitter);
        }
    }

    pub(crate) fn run(&mut self, seconds: f64) {
        let end = self.now() + seconds;
        while self.now() < end {
            self.frame();
        }
    }

    // Until it holds, `most` seconds at the longest.
    pub(crate) fn until(&mut self, most: f64, f: impl Fn(&Run) -> bool) -> bool {
        let end = self.now() + most;
        while self.now() < end {
            if f(self) {
                return true;
            }
            self.frame();
        }
        f(self)
    }

    pub(crate) fn join(&mut self, k: usize) {
        let (url, word, stamp) = (self.url.clone(), self.word.clone(), self.stamp);
        self.riders[k].join(&url, &word, stamp);
    }

    pub(crate) fn say(&mut self, k: usize, a: Ask) {
        let now = self.now();
        let late = self.delay / 1000.0;
        self.riders[k].up.put(now, late, ask::write(&a));
    }

    // As the game asks for it: a wish, which netplay says.
    pub(crate) fn board(&mut self, k: usize, id: u32, place: u8) {
        self.riders[k].led.wishes.push(Wish::Board { id: id, home: Home { kind: CAR, cx: 0, cy: 0, n: 0 }, place: place });
    }

    pub(crate) fn board_home(&mut self, k: usize, h: Home, place: u8) {
        self.riders[k].led.wishes.push(Wish::Board { id: 0, home: h, place: place });
    }

    // How fast (in 8ths of a unit a second) by the latest Rolls of it that the player has heard.
    fn heard_pace(&self, k: usize, id: u32) -> Option<i32> {
        self.riders[k].rolls.iter().filter(|r| r.0 .1 == id).max_by_key(|r| r.0 .0).map(|r| (r.1.speed as i32 - 32768).abs())
    }

    // The player walks to there.
    pub(crate) fn walk_to(&mut self, k: usize, to: (f64, f64), most: f64) -> bool {
        let from = self.riders[k].led.feet.place();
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
        if let Some(ride) = driver.and_then(|d| self.riders[d].led.ride) {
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
    pub(crate) fn get_out(&mut self, k: usize) -> bool {
        self.riders[k].dice_drives = false;
        self.riders[k].press = keys(128, 128, BRAKE, self.riders[k].press.yaw);
        self.until(8.0, |s| s.riders[k].led.ride.map_or(true, |r| of(&r).2 == 0.0));
        self.run(0.4);
        self.riders[k].led.wishes.push(Wish::Leave);
        let out = self.until(3.0, |s| s.riders[k].sits().0 == 0 && s.riders[k].led.placed);
        self.riders[k].press = keys(128, 128, 0, self.riders[k].press.yaw);
        out
    }
}

fn lines_of(r: &Rider) -> String {
    r.fixes.iter().map(|f| format!("     {}\n", f)).collect()
}

// What a driver's own prediction was worth: no Ride other than its own but where the server had let inputs go, or where the car ran a
// zombie over, which slows it on the server alone (one Ride for each that is heard, at most).
pub(crate) fn judged(check: &mut Check, r: &Rider, least: u32, what: &str) {
    let led = &r.led;
    let ok = led.checked >= least && r.wrong() <= r.let_go + r.thuds;
    check.timed(ok, &format!("{}: of {} Rides {} were others than its own, on foot {} of {} ({} of them after the server let inputs go, {} zombies run over)", what, led.checked, led.off_wheel, led.corrected - led.off_wheel, led.walked, r.let_go, r.thuds));
    print!("{}", lines_of(r));
}

// ---- where the players are put

// The car or bicycle of the seed's that will do for the lane, near a town's middle.
struct Spot {
    home: Home,
    stand: Stand,
}

// Is the way from a to b free of everything that stops a walker?
pub(crate) fn free(world: &World, a: (f64, f64), b: (f64, f64), near: &mut Vec<Obstacle>) -> bool {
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

pub(crate) fn line_of(h: &Home) -> String {
    format!("{} {} {} {}", h.kind, h.cx, h.cy, h.n)
}

pub(crate) fn home_in(line: &str) -> Home {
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
    let p = r.led.feet.place();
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
    let came = s.until(30.0, |s| s.riders.iter().all(|r| r.led.placed));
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
        let p = s.riders[A].led.feet.place();
        walker::turn_of((-(cx - p[0])).atan2(-(cy - p[1])) as f32)
    };
    s.riders[A].press = keys(255, 128, 0, yaw);
    let until = s.now() + 6.0;
    while s.now() < until && !s.riders[A].reaches(&stand) {
        s.frame();
    }
    // (a little on, against the car: the server is some inputs behind)
    s.run(0.4);
    let sent = s.riders[A].led.seq();
    s.board_home(A, car, 255);
    let got_in = s.until(4.0, |s| s.riders[A].sits().0 != 0);
    let old = s.riders[A].led.seq() - sent;
    s.riders[A].press = keys(128, 128, 0, yaw);
    s.run(1.5);
    let id = s.riders[A].sits().0;
    let still = s.riders[A].rides.values().filter_map(|b| Ride::from_bytes(CAR, b)).map(|r| of(&r)).filter(|r| r.0 != cx || r.1 != cy || r.2 != 0.0).count();
    let told = s.riders[A].rides.len();
    check.line(got_in && s.riders[A].sits().1 == 0 && old >= 3 && told > 10 && still == 0, &format!("W held up to the car and into it: {} inputs of the old turn after Board, and in {} of {} Rides the car had moved", old, still, told));
    let led = &s.riders[A].led;
    check.timed(s.riders[A].wrong() <= s.riders[A].let_go, &format!("and nothing was corrected ({} at the wheel, {} on foot)", led.off_wheel, led.corrected - led.off_wheel));
    if !got_in {
        print!("{}", lines_of(&s.riders[A]));
        return end(&check);
    }

    // a second one into the same car, who goes along
    s.board(B, id, 255);
    let in_too = s.until(5.0, |s| s.riders[B].sits().0 != 0);
    check.line(in_too && s.riders[B].sits() == (id, 1), "a second one gets into the same car, into the place beside the driver");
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
    let from = s.riders[C].led.feet.place();
    let through = (2.0 * cx - from[0], 2.0 * cy - from[1]);
    s.riders[C].way = VecDeque::from([through]);
    let mut least = 1.0e9f64;
    let until = s.now() + 8.0;
    while s.now() < until && !s.riders[C].way.is_empty() {
        s.frame();
        let p = s.riders[C].led.feet.place();
        least = least.min((p[0] - cx).hypot(p[1] - cy));
    }
    s.run(1.0);
    check.line(least < 12.0 && feet_off(&s.riders[C], from) > 180.0, &format!("another walks through where it had stood ({:.1} units from its middle)", least));

    // the gate: through the town by dice, a car and a bicycle at once
    s.board_home(D, bike, 255);
    let on = s.until(5.0, |s| s.riders[D].sits().0 != 0);
    let pedals = s.riders[D].sits().0;
    check.line(on, "one gets onto a bicycle");
    for k in [A, D] {
        let r = &mut s.riders[k];
        r.led.checked = 0;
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
        if s.riders[D].sits().0 != 0 {
            riding += s.now() - before;
        } else if s.riders[D].led.placed && again < 3 && pedals != 0 {
            // (thrown off: onto it again)
            again += 1;
            s.riders[D].dice_drives = false;
            s.run(2.0);
            if s.walk_up(D, pedals, None) {
                s.board(D, pedals, 255);
                s.until(3.0, |s| s.riders[D].sits().0 != 0);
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
    let over = s.until(4.0, |s| s.riders[B].sits() == (id, 0));
    s.riders[B].went = 0.0;
    s.riders[B].led.checked = 0;
    s.riders[B].at = None;
    s.riders[B].left = 0;
    s.riders[B].dice_drives = true;
    s.run(5.0);
    check.line(over && s.riders[B].went > 100.0 && s.riders[B].led.checked > 40, &format!("the other moves over to the wheel and drives it: {:.0} m", s.riders[B].went * 0.03));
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
    let fast = s.riders[B].led.ride.map_or(0.0, |r| of(&r).2.abs());
    // Leave at speed; from far away; of homes that are none; on foot; while sitting elsewhere
    s.say(B, Ask::Leave);
    s.board(A, id, 255);
    s.board(A, 4000000, 255);
    s.say(A, Ask::Leave);
    let p = s.riders[A].led.feet.chunk();
    for h in [Home { kind: 7, cx: p[0], cy: p[1], n: 0 }, Home { kind: CAR, cx: p[0], cy: p[1], n: 500 }, Home { kind: BIKE, cx: p[0], cy: p[1], n: 5000 }, Home { kind: CAR, cx: 30000, cy: -30000, n: 0 }, car] {
        s.board_home(A, h, 255);
    }
    s.board(D, id, 255);
    s.run(0.3);
    // Steps of another turn: nothing pressed, on both sides
    s.riders[B].led.askew = 1;
    s.run(1.5);
    let slower = s.riders[B].led.ride.map_or(0.0, |r| of(&r).2.abs());
    s.riders[B].led.askew = 0;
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
    // (the car waits now that it stands with somebody in it, and says so: who sits where is as before)
    let sat = s.riders[C].heard[..heard].iter().rev().find(|h| h.0 == id).map(|h| h.2.clone());
    let same = s.riders[C].heard[heard..].iter().all(|h| h.0 == id && (h.1 == HELD || h.1 == ROLLS) && Some(&h.2) == sat.as_ref()) && s.riders.iter().zip(seated.iter()).all(|(r, n)| r.seats.len() == *n);
    check.line(same && heeded && s.riders[B].sits() == (id, 0), &format!("Leave at speed, Board from far away, of homes that are none and while sitting, {} times Board in 4 s: nothing changes", asked));
    check.line(fast > 100.0 && slower < fast, &format!("inputs of another turn press nothing: from {:.1} to {:.1} m/s", fast * 0.03, slower * 0.03));
    judged(&mut check, &s.riders[B], 80, "and the driver is where the server has it all the while");
    // of a place that is taken
    s.until(5.0, |s| s.riders[B].led.ride.map_or(false, |r| of(&r).2 == 0.0));
    s.run(0.5);
    let reached = s.walk_up(A, id, Some(B));
    let before = s.riders[A].seats.len();
    s.board(A, id, 0);
    s.run(1.0);
    let refused = s.riders[A].seats.len() == before && s.riders[A].sits().0 == 0;
    s.board(A, id, 255);
    let after = s.until(4.0, |s| s.riders[A].sits() == (id, 1));
    check.line(reached && refused && after, &format!("a taken place is refused (and the free one beside it is not): {} {} {}", reached, refused, after));
    let out = s.get_out(A);
    check.line(out, "and it gets out again");

    // a car comes to rest on somebody: who has just got out beside it walks to where it will be
    let from = s.riders[B].led.ride.map_or((0.0, 0.0, 0.0), |r| of(&r));
    let mut plan = None;
    'spot: for held in [40u32, 60, 30, 80, 50, 20, 100, 70] {
        for gas in [255u8, 0] {
            for wheel in [128u8, 255, 0] {
                let mut ride = match s.riders[B].led.ride {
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
    let stood = s.riders[A].led.feet.place();
    let strayed = s.riders[A].led.corrected - s.riders[A].led.off_wheel;
    let n = s.riders[B].led.seq();
    s.riders[B].press = keys(gas, wheel, 0, yaw);
    s.riders[B].then = Some((n + held, keys(128, 128, BRAKE, yaw)));
    while s.riders[B].led.seq() < n + held {
        s.frame();
    }
    let out = s.get_out(B);
    s.run(1.5);
    let pushed = feet_off(&s.riders[A], stood);
    let r = &mut s.riders[A];
    let p = r.led.feet.place();
    let deep = r.box_of(id).map(|o| inside(&o, p[0], p[1]));
    let how = r.records.get(&id).map(|r| r.0.how);
    check.line(out && how == Some(STANDS) && pushed > 3.0 && deep.map_or(false, |d| d <= -BODY_RADIUS * 0.5), &format!("a car comes to rest on somebody: it is pushed {:.0} units, and stands beside it", pushed));
    // (the server alone pushes who stands before a car that moves, and its own game hears it in the reports: from then on they agree)
    let pushes = s.riders[A].led.corrected - s.riders[A].led.off_wheel - strayed;
    s.run(1.0);
    let now = s.riders[A].led.corrected - s.riders[A].led.off_wheel - strayed;
    check.timed(now == pushes, &format!("and from then on both sides agree where ({} corrections while it was pushed, {} after)", pushes, now - pushes));
    print!("{}", lines_of(&s.riders[A]));

    // and it is stopped by the car where it stands now
    let bx = s.riders[A].box_of(id);
    if let Some(o) = bx {
        let strayed = s.riders[A].led.corrected - s.riders[A].led.off_wheel;
        let p = s.riders[A].led.feet.place();
        let yaw = walker::turn_of((-(o.x - p[0])).atan2(-(o.y - p[1])) as f32);
        s.riders[A].press = keys(255, 128, 0, yaw);
        let mut most = -1.0e9f64;
        let until = s.now() + 2.5;
        while s.now() < until {
            s.frame();
            let p = s.riders[A].led.feet.place();
            most = most.max(inside(&o, p[0], p[1]));
        }
        s.riders[A].press = keys(128, 128, 0, yaw);
        s.run(1.0);
        check.line(most < 0.0 && most > -3.0 * BODY_RADIUS, &format!("it walks at the car where it stands and is stopped ({:.1} units from its side)", -most));
        check.timed(s.riders[A].led.corrected - s.riders[A].led.off_wheel == strayed, "without a correction");
    } else {
        check.line(false, "the car stands where it was left");
    }

    // the line breaks while driving
    let reached = s.walk_up(A, id, None);
    s.board(A, id, 255);
    let back = s.until(4.0, |s| s.riders[A].sits() == (id, 0) && s.riders[A].led.ride.is_some());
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
    let told = s.until(6.0, |s| s.riders[A].led.placed || s.riders[A].sits().0 != 0);
    s.run(1.0);
    let seat = s.riders[A].seats.get(seats_before).copied();
    check.line(told && s.riders[A].sits() == (id, 0) && seat == Some((1, id, 0)), &format!("back within 15 s it still sits in it, and is told so ({:?})", seat));
    // its page is not shown for longer than that, with the line there: no input comes
    s.riders[B].rolls.clear();
    s.riders[A].press = s.riders[A].way_out(120);
    let driving = s.until(8.0, |s| s.heard_pace(B, id).map_or(false, |v| v > 480));
    let heard = s.riders[C].heard.len();
    s.riders[A].away = true;
    s.riders[B].rolls.clear();
    s.run(17.0);
    let last = s.riders[B].rolls.iter().filter(|r| r.0 .1 == id).max_by_key(|r| r.0 .0).map(|r| r.1.speed);
    let fastest = s.riders[B].rolls.iter().filter(|r| r.0 .1 == id).map(|r| (r.1.speed as i32 - 32768).abs()).max().unwrap_or(0);
    let same = s.riders[C].heard[heard..].iter().filter(|h| h.0 == id).all(|h| h.2.first() == Some(&who[A]));
    s.riders[A].press = keys(128, 128, 0, yaw);
    s.riders[A].away = false;
    s.run(3.0);
    let wrong = s.riders[A].led.corrected;
    s.run(2.0);
    let agrees = s.riders[A].led.corrected == wrong && s.riders[A].sits() == (id, 0) && s.riders[A].led.ride.map_or(false, |r| of(&r).2 == 0.0);
    check.line(driving && fastest > 240 && last == Some(32768) && same && agrees, &format!("it sends nothing for 17 s at {:.1} m/s, with its line open: the car rolls out and stands ({:?}), it keeps its seat ({}), and goes on from where the server has the car ({})", fastest as f64 / 8.0 * 0.03, last, same, agrees));
    s.riders[A].cut();
    let heard = s.riders[C].heard.len();
    s.run(17.0);
    let freed = s.riders[C].heard[heard..].iter().any(|h| h.0 == id && h.1 == STANDS && h.2.iter().all(|&w| w == 0));
    let seats_before = s.riders[A].seats.len();
    s.join(A);
    let came = s.until(20.0, |s| s.riders[A].led.placed);
    s.run(1.0);
    let r = &mut s.riders[A];
    let p = r.led.feet.place();
    let deep = r.box_of(id).map(|o| (inside(&o, p[0], p[1]), (p[0] - o.x).hypot(p[1] - o.y)));
    check.line(freed && came && r.sits().0 == 0 && r.seats.len() == seats_before && deep.map_or(false, |d| d.0 <= -BODY_RADIUS * 0.5 && d.1 < 150.0), &format!("after more than 15 s the seat is free and it stands beside the car ({:?})", deep));

    // a rider comes off
    s.riders[D].dice_drives = false;
    if s.riders[D].sits().0 == 0 && s.walk_up(D, pedals, None) {
        s.board(D, pedals, 255);
    }
    s.until(5.0, |s| s.riders[D].sits().0 != 0 && s.riders[D].led.ride.is_some());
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
    s.riders[D].led.corrected = 0;
    s.riders[D].led.off_wheel = 0;
    s.riders[D].let_go = 0;
    s.riders[D].fixes.clear();
    s.riders[D].press = press;
    s.riders[D].then = Some((s.riders[D].led.seq() + inputs, then));
    let fell = s.until(20.0, |s| s.riders[D].led.fell().is_some());
    s.riders[D].then = None;
    let at = s.riders[D].led.fell().unwrap_or(0);
    // W stays held all the way
    s.riders[D].press = keys(255, 128, 0, press.yaw);
    let got_off = s.until(3.0, |s| s.riders[D].sits().0 == 0 && s.riders[D].led.placed);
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
    check.line(fell && got_off && s.riders[D].foresaw && how.map_or(false, |h| h.1 == 0 && h.2 == 1), &format!("a rider comes off a bicycle and is told that it is down ({:?})", how));
    // (it may be pushed a little off the bicycle that lies there)
    check.line(down.len() >= 3 && got_up < 12.0 && moved > 60.0, &format!("W held: it lies still for the {} inputs that it is down, and goes then ({:.0} units before, {:.0} in the end)", DOWN, got_up, moved));
    s.run(4.0);
    let lies = s.riders[C].records.get(&pedals).map_or(0, |r| r.0.how);
    check.line(lies == LIES_LEFT || lies == LIES_RIGHT, "and the bicycle lies");
    let r = &s.riders[D];
    check.timed(r.wrong() <= r.let_go, &format!("and nothing is corrected because of it ({} at the wheel, {} on foot)", r.led.off_wheel, r.led.corrected - r.led.off_wheel));
    print!("{}", lines_of(r));
    end(&check);
}

