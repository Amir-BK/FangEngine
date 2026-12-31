// Somebody at a wheel, for what tools/check-saves.sh and tools/check-horde.sh ask of the server's cars and bicycles (docs/design/vehicles.md),
// and for the lane of aircraft (airmen.rs).
// These drivers do not go ahead of the server on their own, as those of rides.rs do: they send what is pressed, with the turn that they were told
// last, and take what the server says. Before a check the server's players are put beside their vehicles in its save (`carry`).

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use fangnet::{Socket, State};
use netplay::PROTOCOL;
use survival::foe::CAR_SLOWING;
use wire_rs::ask::{self, Ask};
use wire_rs::tell::{self, Roll, Tell};
use worldlib::cardrive::Way;
use worldlib::fleet::{self, Home, Ride, Stand, BIKE, CAR, DIVER, GONE, HELICOPTER, LIES_LEFT, LIES_RIGHT, PLANE, ROLLS, STANDS};
use worldlib::fleetair;
use worldlib::obstacle::Obstacle;
use worldlib::ride::{self, DiveRide};
use worldlib::throng::{DOWN, HUNTS, LOOKS, LUNGES, SEES, WINDS};
use worldlib::walker::{self, Feet, Press};
use worldlib::world::World;

use crate::horde;
use crate::ladder::{end, players, put_in};
use crate::Check;

// How a record was told last: where and which way as bits.
#[derive(Clone, PartialEq)]
pub struct Told {
    pub home: Home,
    pub how: u8,
    pub at: [u64; 3],
    pub looks: [u8; 3],
    pub seats: Vec<u16>,
    pub tilt: (u32, u16, u16), // how high and how tilted a wreck lies: z, pitch, roll
}

// A `Ride` as it was told: the last input that is in it, of which vehicle (0: a jump) and its bits.
pub struct Ridden {
    pub answered: u32,
    pub id: u32,
    pub kind: u8,
    pub bits: Vec<u8>,
}

// What one was told that has to be seen in its order.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Said {
    Seated(u32),
    Moved(u8),
}

pub struct Wheel {
    pub socket: Option<Socket>, // None: the line is broken, or not there yet
    name: String,
    key: Vec<u8>,
    greeted: bool,
    pub away: bool, // sends nothing that is pressed, with the line open: a page that is not shown
    pub seq: u32,
    pub turn: u8,
    pub pitch: u16,
    pub pressed: Vec<(u32, Press, u8)>, // every input that was sent: its number, what was pressed, the turn
    pub ridden: Vec<Ridden>,
    pub rolls: HashMap<u32, (Roll, Instant)>, // the last that was told of each vehicle or jumper, and when
    pub rolls_far: f64,            // the farthest one of them was from where he stood when told, game units
    pub others: Vec<u16>,          // who walks near him, by the last message of the step
    pub keys: (u8, u8, u16, u16), // ahead, aside, held, yaw
    pub who: u16,
    pub id: u32,
    pub place: u8,
    pub own: Option<[f64; 3]>,
    pub ride: Option<Ride>,
    pub stands: HashMap<u32, Told>,
    pub heard: Vec<(u8, u8, [f64; 2])>, // what was heard once: what, how fast, where
    pub heard_rides: Vec<usize>,        // and how many Rides had come before each
    pub herd: Vec<horde::Z>,            // the zombies as he was told of them last
    pub fell: HashSet<u32>,             // and every one that he has been told of as it falls
    pub said: Vec<Said>,
    pub closed: bool,
}

pub struct Gang {
    pub all: Vec<Wheel>,
    pub mute: bool, // nobody sends what is pressed: the server walks nobody, and a figure stays where it was put
    stamp: u32,
    word: String,
    from: Instant,
    sent: u64,
}

impl Gang {
    pub fn new(url: &str, word: &str, stamp: u32, kept: &str) -> Gang {
        let all = players(kept).into_iter().enumerate().map(|(k, (key, _))| Wheel { socket: Socket::open(url).ok(), name: format!("L{}", k), key: key, greeted: false, away: false, seq: 0, turn: 0, pitch: 16384, pressed: Vec::new(), ridden: Vec::new(), rolls: HashMap::new(), rolls_far: 0.0, others: Vec::new(), keys: (128, 128, 0, 0), who: 0, id: 0, place: 0, own: None, ride: None, stands: HashMap::new(), heard: Vec::new(), heard_rides: Vec::new(), herd: Vec::new(), fell: HashSet::new(), said: Vec::new(), closed: false }).collect();
        Gang { all: all, mute: false, stamp: stamp, word: word.to_string(), from: Instant::now(), sent: 0 }
    }

    // The line of `k` breaks, and nothing more goes from him.
    pub fn drop_line(&mut self, k: usize) {
        self.all[k].socket = None;
        self.all[k].who = 0;
    }

    // And he comes again with the key that he has: what he is told then says where and what he is.
    pub fn come_back(&mut self, k: usize, url: &str) {
        let w = &mut self.all[k];
        w.socket = Socket::open(url).ok();
        w.greeted = false;
        w.id = 0;
        w.place = 0;
        w.own = None;
        w.ride = None;
        w.stands.clear();
    }

    pub fn now(&self) -> f64 {
        self.from.elapsed().as_secs_f64()
    }

    // What has come is taken, and thirty times a second everybody sends what is pressed.
    pub fn frame(&mut self) {
        std::thread::sleep(Duration::from_millis(5));
        for w in self.all.iter_mut() {
            w.hear(self.stamp, &self.word);
        }
        let due = (self.now() * 30.0) as u64;
        // (a program that had to wait does not send it all at once)
        self.sent = self.sent.max(due.saturating_sub(10));
        while self.sent < due {
            self.sent += 1;
            if self.mute {
                continue;
            }
            for w in self.all.iter_mut() {
                if w.who != 0 && !w.away {
                    w.seq += 1;
                    let (ahead, aside, held, yaw) = w.keys;
                    let step = Ask::Step { seq: w.seq, ahead: ahead, aside: aside, held: held, yaw: yaw, pitch: w.pitch, turn: w.turn };
                    w.pressed.push((w.seq, Press { ahead: ahead, aside: aside, held: held, yaw: yaw, pitch: w.pitch }, w.turn));
                    w.say(step);
                }
            }
        }
    }

    pub fn run(&mut self, seconds: f64) {
        let end = self.now() + seconds;
        while self.now() < end {
            self.frame();
        }
    }

    pub fn until(&mut self, most: f64, f: impl Fn(&Gang) -> bool) -> bool {
        let end = self.now() + most;
        while self.now() < end {
            if f(self) {
                return true;
            }
            self.frame();
        }
        f(self)
    }

    // Everybody is on the island, knows where he stands, and has been told of so many records.
    pub fn arrive(&mut self, records: usize) -> bool {
        self.until(30.0, move |g| g.all.iter().all(|w| w.who != 0 && w.own.is_some() && w.stands.len() >= records))
    }

    // `k` asks for a place in the seed's one of that home, or with an `id` in that record, and sits there within 5 s.
    pub fn board(&mut self, k: usize, home: Home, id: u32) -> bool {
        let ask = if id != 0 {
            Ask::Board { kind: 0, area_x: 0, area_y: 0, n: 0, id: id, place: 255 }
        } else {
            Ask::Board { kind: home.kind, area_x: (home.cx + 32768) as u16, area_y: (home.cy + 32768) as u16, n: home.n, id: 0, place: 255 }
        };
        self.all[k].say(ask);
        self.until(5.0, move |g| g.all[k].id != 0)
    }

    pub fn leave(&mut self, k: usize) -> bool {
        self.all[k].say(Ask::Leave);
        self.until(5.0, move |g| g.all[k].id == 0)
    }

    // A driver presses these for so long.
    pub fn press(&mut self, k: usize, ahead: u8, aside: u8, held: u16, seconds: f64) {
        self.all[k].keys = (ahead, aside, held, self.all[k].keys.3);
        self.run(seconds);
        self.all[k].keys = (128, 128, 0, self.all[k].keys.3);
    }

    // Until the vehicle that `k` drives has been where it is for a second.
    pub fn rests(&mut self, k: usize) -> bool {
        let end = self.now() + 15.0;
        let (mut was, mut since) = (None, self.now());
        while self.now() < end {
            self.frame();
            let at = self.all[k].ride.map(|r| rolled(&r));
            if at != was {
                was = at;
                since = self.now();
            } else if at.is_some() && self.now() > since + 1.0 {
                return true;
            }
        }
        false
    }
}

impl Wheel {
    pub fn say(&mut self, ask: Ask) {
        if let Some(s) = self.socket.as_mut() {
            s.send(&ask::write(&ask));
        }
    }

    fn hear(&mut self, stamp: u32, word: &str) {
        let s = match self.socket.as_mut() {
            Some(s) => s,
            None => return,
        };
        if s.state() == State::Open && !self.greeted {
            self.greeted = true;
            s.send(&ask::write(&Ask::Hello { protocol: PROTOCOL, world: stamp, key: self.key.clone(), name: self.name.as_bytes().to_vec(), word: word.as_bytes().to_vec(), looks: Vec::new() }));
        }
        while let Some(m) = s.next() {
            if m[0] == horde::HERD {
                self.herd = horde::Report::of(0.0, &m).list;
                self.fell.extend(self.herd.iter().filter(|z| z.state == DOWN).map(|z| z.id));
                continue;
            }
            match tell::read(&m) {
                Some(Tell::Welcome { who, .. }) => self.who = who,
                Some(Tell::Now { own, others, .. }) => {
                    self.own = Some([f64::from_bits(own.x), f64::from_bits(own.y), f64::from_bits(own.z)]);
                    self.others = others.iter().map(|o| o.who).collect();
                }
                Some(Tell::Seated { turn, id, place }) => {
                    self.turn = turn;
                    self.id = id;
                    self.place = place;
                    self.ride = None;
                    self.said.push(Said::Seated(id));
                }
                Some(Tell::Moved { why }) => self.said.push(Said::Moved(why)),
                Some(Tell::Ride { answered, id, kind, bits, .. }) => {
                    self.ride = Ride::from_bytes(kind, &bits);
                    self.ridden.push(Ridden { answered: answered, id: id, kind: kind, bits: bits });
                }
                Some(Tell::Rolls { list, .. }) => {
                    for r in list {
                        if let Some(own) = self.own {
                            let at = |v: u32| ((v as f64) - 2147483648.0) / 256.0;
                            self.rolls_far = self.rolls_far.max((at(r.x) - own[0]).hypot(at(r.y) - own[1]));
                        }
                        self.rolls.insert(r.id, (r, Instant::now()));
                    }
                }
                Some(Tell::Stands { id, kind, area_x, area_y, n, how, x, y, angle, style, look, paint, seats, z, pitch, roll }) => {
                    if how == GONE {
                        self.stands.remove(&id);
                    } else {
                        let home = Home { kind: kind, cx: area_x as i32 - 32768, cy: area_y as i32 - 32768, n: n };
                        self.stands.insert(id, Told { home: home, how: how, at: [x, y, angle], looks: [style, look, paint], seats: seats, tilt: (z, pitch, roll) });
                    }
                }
                Some(Tell::Heard { what, loud, x, y, .. }) => {
                    let at = |v: u32| ((v as f64) - 2147483648.0) / 256.0;
                    self.heard.push((what, loud, [at(x), at(y)]));
                    self.heard_rides.push(self.ridden.len());
                }
                _ => {}
            }
        }
        self.closed = s.state() == State::Closed;
    }
}

// Where a ride is, and how fast it goes.
fn rolled(r: &Ride) -> (u32, u32, u16) {
    let v = fleet::rolls(r);
    (v.x, v.y, v.speed)
}

fn stands_of(r: &Ride, t: &Told) -> Stand {
    fleet::stands(r, &t.home, t.looks)
}

// ---- what a ride's bits are held against

// What one player's inputs step: the ride that it drives, or itself in the air.
#[derive(Clone, Copy)]
pub enum Body {
    Sits(Ride),
    Falls(DiveRide),
}

impl Body {
    fn of(kind: u8, bits: &[u8]) -> Option<Body> {
        if kind == DIVER { DiveRide::get(bits).map(Body::Falls) } else { Ride::from_bytes(kind, bits).map(Body::Sits) }
    }

    // What an input counts as when what was pressed in it does not count.
    fn still(&self, press: &Press) -> Press {
        match self {
            Body::Sits(r) => r.still(press),
            Body::Falls(d) => fleetair::still_diving(d),
        }
    }

    // `press` None: nobody at the wheel, which only what stays on the ground or the water can be stepped with.
    fn step(&mut self, world: &mut World, press: Option<&Press>, near: &mut Vec<Obstacle>) {
        match self {
            Body::Sits(r) => {
                let c = r.chunk();
                world.settle(c[0], c[1], walker::NEAR);
                let _ = fleet::step(world, r, press, near);
            }
            Body::Falls(d) => {
                let press = match press {
                    Some(p) => p,
                    None => return,
                };
                let c = fleetair::feet_of(d).chunk();
                world.settle(c[0], c[1], walker::NEAR);
                let _ = fleetair::dive(world, d, press);
            }
        }
    }

    // Does the server go on pressing nothing for it (in the air), and not leave the wheel to nobody?
    fn holds(&self) -> bool {
        match self {
            Body::Sits(r) => r.kind() == PLANE || r.kind() == HELICOPTER,
            Body::Falls(_) => true,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        match self {
            Body::Sits(r) => r.bytes(),
            Body::Falls(d) => d.bytes(),
        }
    }
}

// The ride or the dive of one player, as this program makes it from his inputs.
pub struct Replay {
    pub k: usize,  // the player
    pub id: u32,   // of the vehicle; 0: in the air
    pub body: Option<Body>,
    turn: u8,
    upto: u32, // the last input that is in it
    pub seen: usize,
    judged: u32,
    wrong: u32,
    let_go: u32, // the server had more inputs than it keeps, and let some go: not judged
}

impl Replay {
    // Taken up anew: the next that is told is where it starts.
    pub fn new(g: &Gang, k: usize, id: u32) -> Replay {
        Replay { k: k, id: id, body: None, turn: g.all[k].turn, upto: 0, seen: g.all[k].ridden.len(), judged: 0, wrong: 0, let_go: 0 }
    }

    pub fn take(&mut self, world: &mut World, w: &Wheel) {
        while self.seen < w.ridden.len() {
            let r = &w.ridden[self.seen];
            self.seen += 1;
            if r.id != self.id || (r.kind == DIVER) != (self.id == 0) {
                continue;
            }
            let mut body = match self.body {
                Some(body) => body,
                None => {
                    self.body = Body::of(r.kind, &r.bits);
                    self.upto = r.answered;
                    continue;
                }
            };
            // the inputs that have come into it since
            let new: Vec<(Press, u8)> = w.pressed.iter().filter(|p| p.0 > self.upto && p.0 <= r.answered).map(|p| (p.1, p.2)).collect();
            self.upto = r.answered;
            if new.len() > 12 {
                self.body = Body::of(r.kind, &r.bits);
                self.let_go += 1;
                continue;
            }
            for (&id, t) in w.stands.iter() {
                world.fleet_put(id, &Stand { home: t.home, how: t.how, x: t.at[0], y: t.at[1], angle: t.at[2], style: t.looks[0], look: t.looks[1], paint: t.looks[2], z: t.tilt.0, pitch: t.tilt.1, roll: t.tilt.2 });
            }
            let mut near = Vec::new();
            for (press, turn) in new {
                let press = if turn == self.turn { press } else { body.still(&press) };
                body.step(world, Some(&press), &mut near);
            }
            self.judged += 1;
            if body.bytes() != r.bits {
                self.wrong += 1;
                self.body = Body::of(r.kind, &r.bits);
            } else {
                self.body = Some(body);
            }
        }
    }

    // The line of this one's player breaks: what is pressed from here on does not reach the server.
    pub fn breaks(&mut self, g: &mut Gang) {
        self.upto = g.all[self.k].seq;
        g.drop_line(self.k);
    }

    // Inputs did not reach the server for a while: how many steps with nothing pressed give the next that is told? None of up to 900: not so.
    pub fn over_a_gap(&mut self, world: &mut World, g: &mut Gang) -> Option<u32> {
        let (mut body, k, seen) = (self.body?, self.k, self.seen);
        if !g.until(10.0, move |g| g.all[k].ridden.len() > seen) {
            return None;
        }
        let r = &g.all[k].ridden[self.seen];
        self.seen += 1;
        // (the server's count of inputs starts anew with a line)
        self.upto = self.upto.max(r.answered);
        let mut near = Vec::new();
        for n in 0..900 {
            if body.bytes() == r.bits {
                self.body = Some(body);
                self.turn = g.all[k].turn;
                return Some(n);
            }
            let press = body.still(&fleetair::still_flying());
            let held = if body.holds() { Some(&press) } else { None };
            body.step(world, held, &mut near);
        }
        self.wrong += 1;
        self.body = Body::of(r.kind, &r.bits);
        self.turn = g.all[k].turn;
        None
    }

    pub fn says(&self, check: &mut Check, what: &str, least: u32) {
        let ok = self.wrong == 0 && self.judged > least && self.let_go * 10 < self.judged;
        check.line(ok, &format!("{}: every Ride that is told is bit for bit what this program makes of the inputs: {} told, {} not so, {} not judged", what, self.judged, self.wrong, self.let_go));
    }
}

// ---- before a check: where the vehicles are that the players are put beside

// So far a car gets from where it stands with nothing but the throttle, in three seconds.
fn runway(world: &mut World, stand: &Stand, near: &mut Vec<Obstacle>) -> f64 {
    let mut ride = fleet::starts(world, stand);
    world.fleet_put(1, &Stand { how: ROLLS, ..*stand });
    world.settle(stand.home.cx, stand.home.cy, walker::NEAR);
    let press = Press { ahead: 255, aside: 128, held: 0, yaw: 0, pitch: 16384 };
    let (x, y) = (f64::from_bits(stand.x), f64::from_bits(stand.y));
    let mut far = 0.0_f64;
    for _ in 0..90 {
        let went = fleet::step(world, &mut ride, Some(&press), near);
        let v = fleet::rolls(&ride);
        let at = [(v.x as f64 - 2147483648.0) / 256.0, (v.y as f64 - 2147483648.0) / 256.0];
        far = far.max((at[0] - x).hypot(at[1] - y));
        if went.bump > 0.0 {
            break;
        }
    }
    world.fleet_put(1, &Stand { how: GONE, ..*stand });
    world.settle(stand.home.cx, stand.home.cy, walker::NEAR);
    far
}

// Straight ahead with the throttle held down (a bicycle pedalled hard), does it run into something (the rider come off) within 10 s? A car
// with a way, as the server drives it (through a fence or a post, which is no crash), and within 5 s also when a zombie that it runs over on the way
// has slowed it: a little slower is soon a glance where it was a crash.
fn hits(world: &mut World, stand: &Stand) -> bool {
    if stand.home.kind == BIKE {
        return hits_from(world, stand, 0, 300);
    }
    [0, 30, 60].iter().all(|&slowed| hits_from(world, stand, slowed, 150))
}

fn hits_from(world: &mut World, stand: &Stand, slowed: u32, most: u32) -> bool {
    let mut near = Vec::new();
    let mut ride = fleet::starts(world, stand);
    world.fleet_put(1, &Stand { how: ROLLS, ..*stand });
    world.settle(stand.home.cx, stand.home.cy, walker::NEAR);
    let held = if stand.home.kind == BIKE { walker::SPRINT } else { 0 };
    let press = Press { ahead: 255, aside: 128, held: held, yaw: 0, pitch: 16384 };
    let mut hit = false;
    for step in 0..most {
        let c = ride.chunk();
        world.settle(c[0], c[1], walker::NEAR);
        if step > 0 && step == slowed {
            if let Ride::Car(r) = &mut ride {
                r.speed = (f64::from_bits(r.speed) * CAR_SLOWING).to_bits();
            }
        }
        let went = fleet::step_on(world, &mut ride, Some(&press), &mut Way::new(None), &mut near);
        if if stand.home.kind == BIKE { went.fell } else { went.bump > 0.0 } {
            hit = true;
            break;
        }
    }
    world.fleet_put(1, &Stand { how: GONE, ..*stand });
    world.settle(stand.home.cx, stand.home.cy, walker::NEAR);
    hit
}

// The chunks round a place are there.
pub fn settle_round(world: &mut World, at: (f64, f64), reach: i32) -> Vec<[i32; 2]> {
    let (tx, ty) = ((at.0 / 1000.0).floor() as i32, (at.1 / 1000.0).floor() as i32);
    let mut eyes = Vec::new();
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            eyes.push([tx + dx, ty + dy]);
        }
    }
    world.set_eyes(&eyes);
    for e in eyes.iter() {
        world.settle(e[0], e[1], walker::NEAR);
    }
    eyes
}

// A vehicle of that kind round a place that one can walk up to and get into, that is as `fit` says, and where one stands to get in.
fn find(world: &mut World, at: (f64, f64), kind: u8, fit: &dyn Fn(&mut World, &Stand) -> bool) -> Option<(Home, Stand, Feet)> {
    let mut near = Vec::new();
    let eyes = settle_round(world, at, 4);
    let (tx, ty) = ((at.0 / 1000.0).floor() as i32, (at.1 / 1000.0).floor() as i32);
    for e in eyes.iter().filter(|e| (e[0] - tx).abs() <= 2 && (e[1] - ty).abs() <= 2) {
        for n in 0..24u16 {
            let home = Home { kind: kind, cx: e[0], cy: e[1], n: n };
            let stand = match fleet::seeded(world, &home) {
                Some(s) => s,
                None => continue,
            };
            if !fit(world, &stand) {
                continue;
            }
            let ride = fleet::starts(world, &stand);
            if let Some(spot) = fleet::beside(world, &ride, 0, true, &mut near) {
                if fleet::reaches(world, &spot, &stand, &mut near) {
                    return Some((home, stand, spot));
                }
            }
        }
    }
    None
}

// The houses within 60 m of a vehicle.
fn houses_round(world: &World, stand: &Stand) -> usize {
    let (x, y) = (f64::from_bits(stand.x), f64::from_bits(stand.y));
    let mut n = 0;
    for c in world.slots.iter().filter(|c| c.live) {
        n += c.obs.iter().filter(|o| o.house && o.own_cx == c.cx && o.own_cy == c.cy && (o.x - x).hypot(o.y - y) < 2000.0).count();
    }
    n
}

// The homes of the vehicles that the players are to get into, one a line.
pub fn homes(kept: &str) -> Vec<Home> {
    let text = std::fs::read_to_string(format!("{}.homes", kept)).unwrap();
    text.lines().map(|l| { let w: Vec<i32> = l.split(' ').map(|w| w.parse().unwrap()).collect(); Home { kind: w[0] as u8, cx: w[1], cy: w[2], n: w[3] as u16 } }).collect()
}

pub fn line_of(h: &Home) -> String {
    format!("{} {} {} {}\n", h.kind, h.cx, h.cy, h.n)
}

// The k-th player who has come is put as the k-th of `plan` says: `car:T` or `bike:T` beside such a one in town T (0 is the nearest to the
// landing), `busy:T` beside a car among many houses in the T-th of the larger towns or the next three, `foot:T` a few steps from where the player before is, `in:T` where a parked car stands. `hits:T`: a car that runs into something,
// driven straight ahead; `falls:T`: a bicycle from which one comes off who pedals hard straight ahead (in town T or one of the next).
fn carry(mut world: World, save: &str, kept: &str, plan: &[String]) {
    let mut check = Check::new();
    let (mids, crowds) = (horde::middles(&world), horde::crowded(&world));
    let mut spots: Vec<(f64, f64, f64)> = Vec::new();
    let mut list = String::new();
    for what in plan {
        let (word, town) = what.split_once(':').unwrap();
        let first = town.parse::<usize>().unwrap();
        let town = mids[first];
        let found = match word {
            "car" => find(&mut world, town, CAR, &|w, s| runway(w, s, &mut Vec::new()) >= 250.0),
            // (among many houses, where many of the dead live: the most that a car in one of these towns has about it)
            "busy" => [24, 18, 12, 6].iter().find_map(|&n| (first..first + 4).find_map(|t| find(&mut world, crowds[t], CAR, &|w, s| houses_round(w, s) >= n && runway(w, s, &mut Vec::new()) >= 250.0))),
            "bike" => find(&mut world, town, BIKE, &|_, _| true),
            "in" => find(&mut world, town, CAR, &|_, _| true),
            // (a car with some room ahead of it, in this town or one of the next, and not one that somebody has already)
            "drive" => (first..mids.len()).find_map(|t| find(&mut world, mids[t], CAR, &|w, s| !list.contains(&line_of(&s.home)) && runway(w, s, &mut Vec::new()) >= 100.0)),
            // (not every town has a car in front of which something is in the way: the next ones are looked through then)
            "hits" => (first..first + 8).find_map(|t| find(&mut world, mids[t], CAR, &hits)),
            "falls" => (first..first + 8).find_map(|t| find(&mut world, mids[t], BIKE, &hits)),
            _ => None,
        };
        match found {
            Some((home, stand, spot)) => {
                let p = if word == "in" { let (x, y) = (f64::from_bits(stand.x), f64::from_bits(stand.y)); [x, y, world.footing(x, y)] } else { spot.place() };
                spots.push((p[0], p[1], p[2]));
                list.push_str(&line_of(&home));
            }
            None => {
                if word == "foot" {
                    if let Some(&(x, y, z)) = spots.last() {
                        spots.push((x + 30.0, y, z));
                        list.push_str(&line_of(&Home { kind: 255, cx: 0, cy: 0, n: 0 }));
                    }
                } else {
                    println!("     nothing found for {}", what);
                }
            }
        }
    }
    std::fs::write(format!("{}.homes", kept), list).unwrap();
    let moved = put_in(save, kept, &spots);
    check.line(moved == plan.len(), &format!("{} of {} players are put beside their vehicles in the save", moved, plan.len()));
    end(&check);
}

// The same save as a server of before the vehicles wrote it: format 5 is format 6 without the list of them, which here is empty.
fn fifth(save: &str) {
    let mut check = Check::new();
    let mut bytes = std::fs::read(save).unwrap();
    let ok = bytes.len() > 24 && bytes[8] == 6 && bytes[bytes.len() - 2..] == [0, 0];
    if ok {
        bytes.truncate(bytes.len() - 2);
        bytes[8] = 5;
        let long = (bytes.len() - 22) as u32;
        bytes[10..14].copy_from_slice(&long.to_le_bytes());
        reseal(&mut bytes);
        std::fs::write(save, bytes).unwrap();
    }
    check.line(ok, "the save, which has no vehicle, is made one of format 5");
    end(&check);
}

// So many records of vehicles (`record` makes each) go into a save of format 6 that has none yet.
pub fn write_records(save: &str, n: u16, records: &[u8]) -> bool {
    let mut bytes = std::fs::read(save).unwrap();
    let ok = bytes.len() > 24 && bytes[8] == 6 && bytes[bytes.len() - 2..] == [0, 0];
    if ok {
        bytes.truncate(bytes.len() - 2);
        bytes.extend_from_slice(&n.to_le_bytes());
        bytes.extend_from_slice(records);
        let long = (bytes.len() - 22) as u32;
        bytes[10..14].copy_from_slice(&long.to_le_bytes());
        reseal(&mut bytes);
        std::fs::write(save, bytes).unwrap();
    }
    ok
}

// The sum of a file's body, as areas' save.rt has it.
fn reseal(bytes: &mut [u8]) {
    let mut sum = 0xcbf29ce484222325u64;
    for b in bytes[22..].iter() {
        sum = sum.wrapping_mul(0x100000001b3).wrapping_add(*b as u64 + 1);
    }
    bytes[14..22].copy_from_slice(&sum.to_le_bytes());
}

// Where the records of vehicles end that begin with their number at `from`, if they are what the rest of the file is (`record` has the layout).
fn records_from(bytes: &[u8], from: usize) -> Option<Vec<usize>> {
    let n = bytes[from] as usize | (bytes[from + 1] as usize) << 8;
    let mut at = from + 2;
    let mut ends = Vec::new();
    for _ in 0..n {
        let ride = *bytes.get(at + 15)? as usize;
        let places = *bytes.get(at + 16 + ride)? as usize;
        at += 17 + ride + 2 * places + 12;
        ends.push(at);
    }
    if n > 0 && at == bytes.len() { Some(ends) } else { None }
}

// The nearest vehicle of the seed to a home, of the same kind and style (so the record keeps its length and its places).
fn nearest_like(world: &mut World, home: &Home, style: u8) -> Stand {
    for r in 0..100i32 {
        for (dx, dy) in (-r..=r).flat_map(|y| (-r..=r).map(move |x| (x, y))).filter(|d| d.0.abs().max(d.1.abs()) == r) {
            for n in 0..8 {
                let there = Home { kind: home.kind, cx: home.cx + dx, cy: home.cy + dy, n: n };
                if let Some(s) = fleet::seeded(world, &there).filter(|s| s.style == style) {
                    return s;
                }
            }
        }
    }
    panic!("no vehicle of kind {} and style {} on the island", home.kind, style)
}

// A save of format 6 that the repository keeps is of the island as it was then: it is made one of this island's. Its vehicles become ones that
// this island has too, and stay where they were left; TO.was is what FROM's .was says of them, with the same done to it.
pub fn restamp(world: &mut World, stamp: u32, from: &str, to: &str) {
    let mut bytes = std::fs::read(from).unwrap();
    assert!(&bytes[..8] == b"FANGSAVE" && bytes[8] == 6, "no save of format 6");
    // (the body starts with the graves, 16 bytes each, and the stamp comes after them)
    let at = 24 + 16 * (bytes[22] as usize | (bytes[23] as usize) << 8);
    bytes[at..at + 4].copy_from_slice(&stamp.to_le_bytes());
    // (and somebody was in its vehicles a moment ago: after two hours they would go home)
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let ends = (at..bytes.len() - 2).find_map(|from| records_from(&bytes, from)).expect("no vehicles in it");
    let was = std::fs::read_to_string(from.replace(".bin", ".was")).unwrap();
    let mut told = String::new();
    for (end, line) in ends.into_iter().zip(was.lines()) {
        bytes[end - 8..end].copy_from_slice(&now.to_le_bytes());
        let mut words: Vec<String> = line.split(' ').map(String::from).collect();
        let number = |k: usize| words[k].parse::<i32>().unwrap();
        let home = Home { kind: number(1) as u8, cx: number(2), cy: number(3), n: number(4) as u16 };
        let style = number(9) as u8;
        let s = nearest_like(world, &home, style);
        // (`record` has the layout: from the kind to the paint)
        let half = |c: i32| ((c + 32768) as u16).to_le_bytes();
        let laid = |h: &Home| [&[h.kind][..], &half(h.cx), &half(h.cy), &h.n.to_le_bytes()].concat();
        let old = laid(&home);
        let k = (at..end).rev().find(|&k| bytes[k..].starts_with(&old) && bytes[k + 8] == style).expect("another vehicle than .was says");
        bytes[k..k + 7].copy_from_slice(&laid(&s.home));
        bytes[k + 9..k + 11].copy_from_slice(&[s.look, s.paint]);
        for (k, v) in [(2, s.home.cx), (3, s.home.cy), (4, s.home.n as i32), (10, s.look as i32), (11, s.paint as i32)] {
            words[k] = v.to_string();
        }
        told.push_str(&format!("{}\n", words.join(" ")));
    }
    reseal(&mut bytes);
    std::fs::write(to, bytes).unwrap();
    std::fs::write(format!("{}.was", to), told).unwrap();
}

// ---- tools/check-saves.sh

// One drives a car off and leaves it, another pedals a little way and stays on the bicycle. What the server holds then goes into `out`, and
// their lines stay open: the server is killed with them.
fn keep(stamp: u32, url: &str, word: &str, kept: &str, out: &str) {
    let mut check = Check::new();
    let homes = homes(kept);
    let mut g = Gang::new(url, word, stamp, kept);
    check.line(g.arrive(0), "two come, one beside a car and one beside a bicycle");
    g.run(2.0);
    let car = g.board(0, homes[0], 0);
    let bike = g.board(1, homes[1], 0);
    check.line(car && bike, "both get in");
    let (car, bike) = (g.all[0].id, g.all[1].id);
    g.press(0, 255, 128, 0, 1.5);
    g.press(0, 128, 128, ride::BRAKE, 0.5);
    g.press(1, 255, 128, 0, 1.0);
    g.press(1, 0, 128, 0, 0.3);
    let still = g.rests(0) && g.rests(1);
    check.line(still && g.leave(0), "the car is driven off and left, and the bicycle stands with its rider on it");
    let settled = g.until(10.0, move |g| g.all[1].stands.get(&car).map_or(false, |t| t.how != ROLLS && t.seats.iter().all(|&s| s == 0)));
    check.line(settled, "everybody is told how the car stands now");
    g.run(1.0);
    let mut text = String::new();
    if let (Some(c), Some(t), Some(r)) = (g.all[1].stands.get(&car).cloned(), g.all[0].stands.get(&bike).cloned(), g.all[1].ride) {
        text.push_str(&told_line(car, &c, c.how, c.at));
        let s = stands_of(&r, &t);
        text.push_str(&told_line(bike, &t, s.how, [s.x, s.y, s.angle]));
    }
    check.line(text.lines().count() == 2, "what the server holds is written down");
    std::fs::write(out, text).unwrap();
    println!("READY");
    g.run(90.0);
    end(&check);
}

pub fn told_line(id: u32, t: &Told, how: u8, at: [u64; 3]) -> String {
    format!("{} {} {} {} {} {} {} {} {} {} {} {}\n", id, t.home.kind, t.home.cx, t.home.cy, t.home.n, how, at[0], at[1], at[2], t.looks[0], t.looks[1], t.looks[2])
}

// Is somebody who stands there inside a vehicle, by the records that he was told and what the seed has?
pub fn inside(world: &mut World, stands: &HashMap<u32, Told>, at: [f64; 3]) -> bool {
    settle_round(world, (at[0], at[1]), 2);
    for (&id, t) in stands {
        world.fleet_put(id, &Stand { home: t.home, how: t.how, x: t.at[0], y: t.at[1], angle: t.at[2], style: t.looks[0], look: t.looks[1], paint: t.looks[2], z: 0, pitch: 0, roll: 0 });
    }
    let feet = Feet { x: at[0].to_bits(), y: at[1].to_bits(), z: at[2].to_bits(), ..Feet::nowhere() };
    fleet::clear(world, &feet, &mut Vec::new()).is_some()
}

// The server has been started again: the vehicles are as `keep` wrote them down, and whoever sat on one stands beside it.
fn back(mut world: World, stamp: u32, url: &str, word: &str, kept: &str, out: &str) {
    let mut check = Check::new();
    let was = std::fs::read_to_string(out).unwrap();
    let mut g = Gang::new(url, word, stamp, kept);
    // (walking would push him out of the bicycle all the same: it is the server that is to have put him beside it)
    g.mute = true;
    let there = g.arrive(was.lines().count());
    g.run(2.0);
    let mut now: Vec<String> = g.all[0].stands.iter().map(|(&id, t)| told_line(id, t, t.how, t.at)).collect();
    now.sort();
    let mut lines: Vec<String> = was.lines().map(|l| format!("{}\n", l)).collect();
    lines.sort();
    let same = there && now == lines && g.all[0].stands.values().all(|t| t.seats.iter().all(|&s| s == 0));
    check.line(same, &format!("both vehicles are there as they were, with nobody in them: {} records", now.len()));
    if !same {
        println!("     was {:?}\n     is  {:?}", lines, now);
    }
    // the rider of the bicycle
    let bike = g.all[0].stands.iter().find(|(_, t)| t.home.kind == BIKE).map(|(&id, t)| (id, t.home, [f64::from_bits(t.at[0]), f64::from_bits(t.at[1])]));
    match (bike, g.all[1].own) {
        (Some((id, home, at)), Some(own)) => {
            let off = (own[0] - at[0]).hypot(own[1] - at[1]);
            let stands = g.all[1].stands.clone();
            let free = !inside(&mut world, &stands, own);
            check.line(g.all[1].id == 0 && free && off < 150.0, &format!("its rider is off it and stands beside it, {:.1} m from its middle, in nothing", off * 0.03));
            check.line(g.board(1, home, id), "and gets on again");
        }
        _ => check.line(false, "a bicycle among them, and its rider"),
    }
    end(&check);
}

// One who was saved where a parked car stands now stands beside it.
fn beside(mut world: World, stamp: u32, url: &str, word: &str, kept: &str) {
    let mut check = Check::new();
    let home = homes(kept)[0];
    let mut g = Gang::new(url, word, stamp, kept);
    g.mute = true;
    let there = g.arrive(0);
    g.run(2.0);
    let stand = fleet::seeded(&mut world, &home);
    match (stand, g.all[0].own) {
        (Some(stand), Some(own)) if there => {
            let (x, y) = (f64::from_bits(stand.x), f64::from_bits(stand.y));
            let off = (own[0] - x).hypot(own[1] - y);
            let was = players(kept)[0].1;
            let was = [f64::from_bits(was[0]), f64::from_bits(was[1]), f64::from_bits(was[2])];
            let none = HashMap::new();
            let before = inside(&mut world, &none, was);
            let free = !inside(&mut world, &none, own);
            check.line(before && free && off < 150.0, &format!("saved where a parked car stands: he stands beside it, {:.1} m from its middle", off * 0.03));
        }
        _ => check.line(false, "one comes back who was saved where a car stands"),
    }
    end(&check);
}

// ---- tools/check-horde.sh

// So many steps with the bell's button down every other one (`every`), or held.
fn ring(g: &mut Gang, k: usize, steps: u64, every: bool) {
    let from = g.sent;
    while g.sent < from + steps {
        let down = !every || (g.sent - from) % 2 == 0;
        g.all[k].keys.2 = if down { ride::BELL } else { 0 };
        g.frame();
    }
    g.all[k].keys.2 = 0;
    g.run(1.0);
}

// The players: one at the wheel of a car that will run into something and one on foot beside it, one on a bicycle from which he will come
// off and one on foot beside him, and one in another town. Who does something is not told of it; who is beside is; who is far off is not.
fn heard(stamp: u32, url: &str, word: &str, kept: &str) {
    let mut check = Check::new();
    let homes = homes(kept);
    let mut g = Gang::new(url, word, stamp, kept);
    check.line(g.arrive(0), "five come: a driver and a cyclist, each with one beside them who listens, and one far away");
    g.run(2.0);
    let on = g.board(2, homes[2], 0);
    check.line(on, "the cyclist gets on");
    let of = |g: &Gang, k: usize, what: u8| g.all[k].heard.iter().filter(|h| h.0 == what).count();
    ring(&mut g, 2, 60, false);
    let at = g.all[2].own.unwrap_or([0.0; 3]);
    let near = g.all[3].heard.first().map_or(1.0e9, |h| (h.2[0] - at[0]).hypot(h.2[1] - at[1]));
    check.line(of(&g, 3, 1) == 1 && near < 60.0, &format!("a bell button held down for 2 s: the one beside hears it ring {} time, {:.1} m from the rider", of(&g, 3, 1), near * 0.03));
    ring(&mut g, 2, 90, true);
    let rings = of(&g, 3, 1).saturating_sub(1);
    check.line(rings >= 6 && rings <= 8, &format!("pressed every other step for 3 s it rings {} times: no oftener than every 12 steps", rings));
    check.line(of(&g, 2, 1) == 0 && of(&g, 4, 1) == 0, "neither the rider is told of it nor the one in another town");
    g.all[2].keys = (255, 128, walker::SPRINT, 0);
    let fell = g.until(12.0, |g| g.all[2].id == 0);
    g.all[2].keys = (128, 128, 0, 0);
    g.run(1.0);
    let how = g.all[3].heard.iter().find(|h| h.0 == 2).map(|h| h.1);
    check.line(fell && of(&g, 3, 2) == 1 && how.map_or(false, |v| v >= 4) && of(&g, 2, 2) == 0, &format!("the cyclist comes off: the one beside hears it, at {} m/s, and he himself is not told", how.unwrap_or(0)));
    let in_car = g.board(0, homes[0], 0);
    g.all[0].keys = (255, 128, 0, 0);
    g.until(12.0, |g| g.all[1].heard.iter().any(|h| h.0 == 3));
    g.all[0].keys = (128, 128, ride::BRAKE, 0);
    g.run(1.0);
    let how = g.all[1].heard.iter().find(|h| h.0 == 3).map(|h| h.1);
    check.line(in_car && how.map_or(false, |v| v >= 1) && of(&g, 0, 3) == 0, &format!("the car runs into something: the one beside hears it, at {} m/s, and its driver is not told", how.unwrap_or(0)));
    check.line(of(&g, 4, 1) + of(&g, 4, 2) + of(&g, 4, 3) == 0, "the one in another town has heard nothing");
    end(&check);
}

// What `k` presses to keep a car moving to and fro about where it stood.
fn about(g: &Gang, k: usize, from: [f64; 3], reverse: &mut bool) -> u8 {
    let angle = match g.all[k].ride {
        Some(Ride::Car(c)) => f64::from_bits(c.angle),
        _ => 0.0,
    };
    let at = g.all[k].own.unwrap_or(from);
    let along = (at[0] - from[0]) * angle.cos() + (at[1] - from[1]) * angle.sin();
    if along > 80.0 {
        *reverse = true;
    } else if along < -20.0 {
        *reverse = false;
    }
    if *reverse { 0 } else { 255 }
}

// Two in a car among zombies, one at the wheel and one beside him: they hear it when it moves, and none of them sees either.
fn driver(stamp: u32, url: &str, word: &str, kept: &str) {
    let mut check = Check::new();
    let homes = homes(kept);
    let mut g = Gang::new(url, word, stamp, kept);
    check.line(g.arrive(0), "two come, beside a car");
    g.run(1.0);
    let both = g.board(0, homes[0], 0) && g.board(1, homes[0], 0);
    check.line(both && g.all[0].place == 0 && g.all[1].place != 0 && g.all[1].id == g.all[0].id, "and get in, the second beside the driver");
    // (for 10 s after one has come no zombie takes notice)
    g.run(11.0);
    let off = |z: &horde::Z, g: &Gang| g.all[0].own.map_or(1.0e9, |p| horde::flat(&z.at, &p));
    let looking = |g: &Gang| g.all[0].herd.iter().filter(|z| z.state == LOOKS && off(z, g) < 900.0).map(|z| z.id).collect::<HashSet<u32>>();
    let watch = |g: &Gang, pursued: &mut u32| {
        *pursued += g.all[0].herd.iter().filter(|z| after(z) && off(z, g) < 900.0).count() as u32;
    };
    let mut known = looking(&g);
    let mut pursued = 0;
    for _ in 0..50 {
        g.run(0.1);
        watch(&g, &mut pursued);
    }
    let before = looking(&g).difference(&known).count();
    known.extend(looking(&g));
    let mut came = HashSet::new();
    let from = g.all[0].own.unwrap_or([0.0; 3]);
    let mut nearest = 1.0e9_f64;
    let mut reverse = false;
    // to and fro until one has come near, then at a stand
    let end_by = g.now() + 90.0;
    while g.now() < end_by && (nearest >= 250.0 || came.is_empty()) {
        g.all[0].keys.0 = about(&g, 0, from, &mut reverse);
        g.run(0.1);
        watch(&g, &mut pursued);
        came.extend(looking(&g).difference(&known).copied());
        nearest = g.all[0].herd.iter().fold(nearest, |n, z| n.min(off(z, &g)));
    }
    check.line(before == 0 && came.len() >= 1, &format!("a car that stands brings none ({} in 5 s), one that moves is heard: {} go to look", before, came.len()));
    g.all[0].keys = (128, 128, ride::BRAKE, 0);
    for _ in 0..150 {
        g.run(0.1);
        watch(&g, &mut pursued);
        nearest = g.all[0].herd.iter().fold(nearest, |n, z| n.min(off(z, &g)));
    }
    let caught = g.all.iter().any(|w| w.said.iter().any(|s| matches!(s, Said::Moved(_))));
    // (that one comes so near is up to where they live, which is another secret on every server, and to the walls between: check-horde tries
    // another server then. That none takes notice of those inside is what this is about, and has a line of its own.)
    check.line(nearest < 300.0, &format!("zombies come up to {:.1} m from the car", nearest * 0.03));
    check.line(pursued == 0 && !caught && g.all[0].id != 0 && g.all[1].id != 0, "none is ever after the driver or the one beside him, and neither is caught");
    end(&check);
}

// The speed of a ride as the game's units a second, whichever way.
fn pace(kind: u8, bits: &[u8]) -> f64 {
    Ride::from_bytes(kind, bits).map_or(0.0, |r| (fleet::rolls(&r).speed as f64 - 32768.0).abs() / 8.0)
}

// The pedal and wheel that bring the car nearest to one of these in a second and a half, without running into anything if that can be.
fn toward(world: &mut World, ride: &Ride, at: &[[f64; 3]]) -> (u8, u8) {
    let mut near = Vec::new();
    let mut best = (f64::MAX, (128, 128));
    for ahead in [255u8, 0] {
        for aside in [128u8, 0, 70, 186, 255] {
            let press = Press { ahead: ahead, aside: aside, held: 0, yaw: 0, pitch: 16384 };
            let mut r = *ride;
            let (mut closest, mut hit) = (1.0e9_f64, false);
            for _ in 0..45 {
                let c = r.chunk();
                world.settle(c[0], c[1], walker::NEAR);
                if fleet::step(world, &mut r, Some(&press), &mut near).bump > 0.0 {
                    hit = true;
                    break;
                }
                let v = fleet::rolls(&r);
                let p = [(v.x as f64 - 2147483648.0) / 256.0, (v.y as f64 - 2147483648.0) / 256.0, 0.0];
                closest = at.iter().fold(closest, |n, z| n.min(horde::flat(&p, z)));
            }
            let score = closest + if hit { 2000.0 } else { 0.0 } + if ahead == 0 { 20.0 } else { 0.0 };
            if score < best.0 {
                best = (score, (ahead, aside));
            }
        }
    }
    best.1
}

// Two in a car drive into the zombies that the car's noise brings: one falls before it, both see that and hear it, and the car is slower for it.
fn runs(mut world: World, stamp: u32, url: &str, word: &str, kept: &str) {
    let mut check = Check::new();
    let homes = homes(kept);
    let mut g = Gang::new(url, word, stamp, kept);
    check.line(g.arrive(0), "two come, beside a car");
    g.run(1.0);
    let both = g.board(0, homes[0], 0) && g.board(1, homes[0], 0);
    check.line(both && g.all[0].place == 0 && g.all[1].id == g.all[0].id, "and get in, the second beside the driver");
    // (for 10 s after one has come no zombie takes notice)
    g.run(11.0);
    let thuds = |w: &Wheel| w.heard.iter().filter(|h| h.0 == 5).count();
    let (mut end_by, mut choose_at) = (g.now() + 75.0, 0.0);
    while g.now() < end_by && (thuds(&g.all[0]) == 0 || thuds(&g.all[1]) == 0) {
        if g.now() >= choose_at && thuds(&g.all[0]) == 0 {
            choose_at = g.now() + 0.4;
            let seen: Vec<[f64; 3]> = g.all[0].herd.iter().filter(|z| z.state != DOWN).map(|z| z.at).collect();
            if let (Some(ride), false) = (g.all[0].ride, seen.is_empty()) {
                for (&id, t) in g.all[0].stands.iter() {
                    world.fleet_put(id, &Stand { home: t.home, how: t.how, x: t.at[0], y: t.at[1], angle: t.at[2], style: t.looks[0], look: t.looks[1], paint: t.looks[2], z: t.tilt.0, pitch: t.tilt.1, roll: t.tilt.2 });
                }
                let from = g.now();
                let (ahead, aside) = toward(&mut world, &ride, &seen);
                // (the first time it loads the town, which takes half a minute on a busy machine)
                end_by += g.now() - from;
                g.all[0].keys = (ahead, aside, 0, 0);
            } else if g.all[0].ride.is_none() {
                // (the first Ride comes with the first key)
                g.all[0].keys = (255, 128, 0, 0);
            }
        }
        g.run(0.03);
    }
    // (the thud comes with its step, the herd that shows the fall with one of the next: it is told of for 2 s)
    let after = g.now();
    while g.now() < after + 0.5 || (g.now() < after + 2.0 && (g.all[0].fell.len() < thuds(&g.all[0]) || g.all[1].fell != g.all[0].fell)) {
        g.run(0.03);
    }
    g.all[0].keys = (128, 128, ride::BRAKE, 0);
    g.run(1.0);
    let both_heard = thuds(&g.all[0]) > 0 && thuds(&g.all[1]) == thuds(&g.all[0]);
    let fallen = g.all[0].fell.len();
    check.line(fallen > 0 && g.all[0].fell == g.all[1].fell, &format!("a car driven into them: {} fall, as the driver and the one beside him see", fallen));
    check.line(both_heard && thuds(&g.all[0]) == fallen, &format!("each is heard once, by the driver too ({} thuds)", thuds(&g.all[0])));
    // (held against where its own inputs take it from the Ride before. Two Rides are two steps or more apart, and on a busy machine several
    // inputs come in them: a car at its top speed has then won back what it lost before the next Ride tells of it. So the speed at the end is not
    // what is asked: the Ride has to be, bit for bit, what the inputs give with the loss taken after one of them, as the server takes it.)
    // (how many Rides had come when the first thud was heard: the Ride of its step is the last of those, or the next)
    let heard_at = g.all[0].heard.iter().zip(g.all[0].heard_rides.iter()).find(|(h, _)| h.0 == 5).map(|(_, &n)| n);
    let n = heard_at.unwrap_or(0);
    let around = &g.all[0].ridden[n.saturating_sub(6)..g.all[0].ridden.len().min(n + 3)];
    let mut near = Vec::new();
    let mut lost = None;
    let mut kept_most = 1.0_f64;
    for pair in around.windows(2) {
        let from = match Ride::from_bytes(pair[0].kind, &pair[0].bits) {
            Some(r) => r,
            None => continue,
        };
        let presses: Vec<Press> = g.all[0].pressed.iter().filter(|p| p.0 > pair[0].answered && p.0 <= pair[1].answered).map(|p| p.1).collect();
        // (the inputs, with the loss after the first `after` of them; more than there are: no loss)
        let mut replay = |after: usize| {
            let mut ride = from;
            for k in 0..=presses.len() {
                if let (true, Ride::Car(c)) = (k == after, &mut ride) {
                    c.speed = (f64::from_bits(c.speed) * CAR_SLOWING).to_bits();
                }
                if let Some(press) = presses.get(k) {
                    let c = ride.chunk();
                    world.settle(c[0], c[1], walker::NEAR);
                    let _ = fleet::step(&mut world, &mut ride, Some(press), &mut near);
                }
            }
            ride
        };
        let would = replay(presses.len() + 1);
        // (or it is plainly slower than that: when it met more than one thing between two Rides, no single loss gives the very bits)
        let going = (fleet::rolls(&would).speed as f64 - 32768.0).abs() / 8.0;
        if going > 90.0 {
            kept_most = kept_most.min(pace(pair[1].kind, &pair[1].bits) / going);
        }
        if would.bytes() != pair[1].bits {
            lost = lost.or((0..=presses.len()).find(|&j| replay(j).bytes() == pair[1].bits).map(|j| (j, presses.len(), pace(pair[1].kind, &pair[1].bits), going)));
        }
    }
    let said = match lost {
        Some((j, of, got, would)) => format!("{:.0} units a second and not {:.0}, the loss after {} of {} inputs", got, would, j, of),
        None => format!("no single loss gives the Ride, the least of them has {:.0} % of its speed", kept_most * 100.0),
    };
    check.line(heard_at.is_some() && (lost.is_some() || kept_most < 0.95), &format!("and the car is slower for it ({})", said));
    end(&check);
}

// Is one of them after somebody?
fn after(z: &horde::Z) -> bool {
    z.state == SEES || z.state == HUNTS || z.state == WINDS || z.state == LUNGES
}

// In each of twelve towns one sits on a bicycle and rings his bell: the zombies that come catch a cyclist as they would one on foot. (Where they live is
// another secret in every world, so how long the first takes is chance: 5 to 144 s in 24 runs.)
fn cyclist(stamp: u32, url: &str, word: &str, kept: &str) {
    let mut check = Check::new();
    let homes = homes(kept);
    let mut g = Gang::new(url, word, stamp, kept);
    check.line(g.arrive(0), &format!("{} come, each beside a bicycle in a town of its own", g.all.len()));
    g.run(1.0);
    let riders: Vec<usize> = (0..g.all.len()).collect();
    let mut on = 0;
    for &k in riders.iter() {
        on += g.board(k, homes[k], 0) as usize;
    }
    check.line(on == riders.len(), &format!("and {} get on", on));
    let bicycles: Vec<u32> = riders.iter().map(|&k| g.all[k].id).collect();
    g.run(11.0);
    let began = g.now();
    let end_by = began + 150.0;
    let caught = |g: &Gang| riders.iter().position(|&k| g.all[k].said.contains(&Said::Moved(1)));
    let mut n = 0;
    while g.now() < end_by && caught(&g).is_none() {
        n += 1;
        for &k in riders.iter() {
            g.all[k].keys.2 = if n % 16 == 0 { ride::BELL } else { 0 };
        }
        g.run(0.1);
    }
    for &k in riders.iter() {
        g.all[k].keys = (128, 128, 0, 0);
    }
    g.run(2.0);
    println!("     caught: {:?} of {}, after {:.0} s", caught(&g), riders.len(), g.now() - began);
    let who = caught(&g).unwrap_or(0);
    let (k, bicycle) = (riders[who], bicycles[who]);
    let said = &g.all[k].said;
    let in_order = said.iter().position(|s| *s == Said::Moved(1)).map_or(false, |m| m > 1 && said[m - 1] == Said::Seated(0) && said[m - 2] == Said::Seated(bicycle));
    check.line(in_order, &format!("a cyclist is caught: he is told that he is off his bicycle and then that he has been carried off ({:?})", said));
    let other = (k + 1) % g.all.len();
    let left = g.all[other].stands.get(&bicycle).map(|t| (t.how, t.seats.iter().all(|&s| s == 0)));
    check.line(left.map_or(false, |(how, free)| free && (how == STANDS || how == LIES_LEFT || how == LIES_RIGHT)), &format!("and the bicycle is left there, standing or lying ({:?})", left));
    end(&check);
}

// ---- a list of records that the check writes into the save itself: nobody drives 256 cars for it

// A vehicle of the seed's, as it stands there, with its ride as a record has it.
type Parked = (Home, Stand, Vec<u8>);

// Those of the chunks round a place.
fn parked(world: &mut World, at: (f64, f64)) -> Vec<Parked> {
    let eyes = settle_round(world, at, 4);
    let (tx, ty) = ((at.0 / 1000.0).floor() as i32, (at.1 / 1000.0).floor() as i32);
    let mut out = Vec::new();
    for e in eyes.iter().filter(|e| (e[0] - tx).abs() <= 2 && (e[1] - ty).abs() <= 2) {
        for kind in [CAR, BIKE] {
            for n in 0..24u16 {
                let home = Home { kind: kind, cx: e[0], cy: e[1], n: n };
                if let Some(stand) = fleet::seeded(world, &home) {
                    out.push((home, stand, fleet::starts(world, &stand).bytes()));
                }
            }
        }
    }
    out
}

// A record as areas' save.rt writes one, with nobody in it. `area`: the chunk that it says it is in; `ago`: seconds since the last was in it.
pub fn record(out: &mut Vec<u8>, id: u32, what: &Parked, area: [i32; 2], ago: u64) {
    let (home, stand, ride) = what;
    let half = |c: i32| ((c + 32768) as u16).to_le_bytes();
    out.extend_from_slice(&id.to_le_bytes());
    out.push(home.kind);
    out.extend_from_slice(&half(home.cx));
    out.extend_from_slice(&half(home.cy));
    out.extend_from_slice(&home.n.to_le_bytes());
    out.extend_from_slice(&[stand.how, stand.style, stand.look, stand.paint, ride.len() as u8]);
    out.extend_from_slice(ride);
    let places = fleet::places(home.kind, stand.style);
    out.push(places);
    out.extend(std::iter::repeat(0).take(2 * places as usize));
    out.extend_from_slice(&half(area[0]));
    out.extend_from_slice(&half(area[1]));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    out.extend_from_slice(&(now - ago).to_le_bytes());
}

// The players of the save are put beside vehicles of the nearest town, and records are written into it. `room`: three players, and 256 records
// of vehicles far away, of which some say that they are here; `again`: one player, and four records that are all but due.
fn fill(mut world: World, save: &str, kept: &str, mode: &str) {
    let mut check = Check::new();
    let mids = horde::middles(&world);
    let room = mode == "room";
    let mut near = Vec::new();
    let mut spots = Vec::new();
    let mut list = String::new();
    let mut here = Vec::new();
    for what in parked(&mut world, mids[0]) {
        let ride = fleet::starts(&world, &what.1);
        match fleet::beside(&world, &ride, 0, true, &mut near) {
            Some(spot) if spots.len() < (if room { 3 } else { 1 }) && fleet::reaches(&world, &spot, &what.1, &mut near) => {
                let p = spot.place();
                spots.push((p[0], p[1], p[2]));
                list.push_str(&line_of(&what.0));
            }
            _ => here.push(what),
        }
    }
    let at = spots.first().map_or([0, 0], |s| [(s.0 / 1000.0).floor() as i32, (s.1 / 1000.0).floor() as i32]);
    let apart = |h: &Home| (h.cx - at[0]).abs().max((h.cy - at[1]).abs()) > 9;
    let mut far: Vec<Parked> = Vec::new();
    for &town in mids.iter().skip(1) {
        if far.len() >= 256 {
            break;
        }
        for what in parked(&mut world, town) {
            if apart(&what.0) && !far.iter().any(|f| f.0 == what.0) {
                far.push(what);
            }
        }
    }
    let moved = put_in(save, kept, &spots);
    std::fs::write(format!("{}.homes", kept), list).unwrap();
    let mut records = Vec::new();
    let home = |h: &Home| [h.cx, h.cy];
    let mut n: u16 = 0;
    if room && far.len() >= 256 {
        // (the oldest says that it is here; the next two are far)
        record(&mut records, 1, &far[0], at, 3000);
        record(&mut records, 2, &far[1], home(&far[1].0), 2900);
        record(&mut records, 3, &far[2], home(&far[2].0), 2800);
        for i in 3..256 {
            record(&mut records, i as u32 + 1, &far[i], at, 2000 - i as u64);
        }
        n = 256;
    } else if !room && far.len() >= 3 && !here.is_empty() {
        // (80 of 120 s: with --sooner 60 it takes two minutes)
        record(&mut records, 1, &far[0], home(&far[0].0), 80);
        record(&mut records, 2, &far[1], home(&far[1].0), 0);
        record(&mut records, 3, &far[2], at, 80);
        record(&mut records, 4, &here[0], home(&far[0].0), 80);
        n = 4;
    }
    let ok = write_records(save, n, &records);
    check.line(ok && n > 0 && moved == spots.len() && moved == (if room { 3 } else { 1 }), &format!("{} records are written into the save, and {} players put beside vehicles that are not among them", n, moved));
    end(&check);
}

// Does everybody have the record, and has nobody?
fn all_have(g: &Gang, id: u32) -> bool {
    g.all.iter().all(|w| w.stands.contains_key(&id))
}
fn none_has(g: &Gang, id: u32) -> bool {
    g.all.iter().all(|w| !w.stands.contains_key(&id))
}

// The list is full: the record that has been unused the longest makes room, if nobody is near it.
fn room(stamp: u32, url: &str, word: &str, kept: &str) {
    let mut check = Check::new();
    let homes = homes(kept);
    let mut g = Gang::new(url, word, stamp, kept);
    let came = g.arrive(256);
    g.run(2.0);
    let full = |g: &Gang| g.all.iter().all(|w| w.stands.len() == 256);
    check.line(came && full(&g) && all_have(&g, 2), "three come, and hear of 256 records, none of which goes by itself");
    let first = g.board(0, homes[0], 0);
    g.run(1.0);
    check.line(first && full(&g) && none_has(&g, 2) && all_have(&g, 1) && all_have(&g, 3), "one gets into a 257th: the longest unused of those nobody is near goes, everybody is told, and an older one that somebody is near stays");
    let second = g.board(1, homes[1], 0);
    g.run(1.0);
    check.line(second && full(&g) && none_has(&g, 3) && all_have(&g, 1), "another into a 258th: the next one goes");
    let third = g.board(2, homes[2], 0);
    g.run(1.0);
    check.line(!third && full(&g) && all_have(&g, 1) && g.all[2].id == 0, "somebody is near all of them now: the third does not get in");
    end(&check);
}

// On a server on which everything comes back 60 times sooner: a record goes home, or stays.
fn again(stamp: u32, url: &str, word: &str, kept: &str) {
    let mut check = Check::new();
    let mut g = Gang::new(url, word, stamp, kept);
    let came = g.arrive(4);
    check.line(came, "one comes, and hears of four records");
    let went = g.until(70.0, |g| none_has(g, 1));
    check.line(went, "one that nobody has used for two minutes, far from everybody, goes home, and he is told");
    g.run(3.0);
    check.line(all_have(&g, 2), "one that was used since stays");
    check.line(all_have(&g, 3), "as does one that he is near");
    check.line(all_have(&g, 4), "and one near whose home he is, wherever it is now");
    end(&check);
}

// What a driver of many does: on through the town with the throttle down, the wheel turned now and then; where he gets nowhere he backs out.
struct Roams {
    was: [f64; 3],
    since: f64,
    back: f64, // till when he backs
    aside: u8,
}

// So many drivers, each in a town of his own, drive for so long.
fn drivers(stamp: u32, url: &str, word: &str, kept: &str, seconds: f64) {
    let mut check = Check::new();
    let homes = homes(kept);
    let mut g = Gang::new(url, word, stamp, kept);
    check.line(g.arrive(0), &format!("{} come, each beside a car in a town of his own", g.all.len()));
    let mut in_cars = 0;
    for k in 0..g.all.len() {
        in_cars += g.board(k, homes[k], 0) as usize;
    }
    check.line(in_cars == g.all.len(), &format!("{} get in", in_cars));
    let mut roams: Vec<Roams> = (0..g.all.len()).map(|_| Roams { was: [0.0; 3], since: 0.0, back: 0.0, aside: 128 }).collect();
    let mut way = vec![0.0_f64; g.all.len()];
    let mut last: Vec<Option<[f64; 3]>> = vec![None; g.all.len()];
    let from = g.now();
    let mut turns = 0u32;
    while g.now() < from + seconds {
        let now = g.now();
        turns += 1;
        for (k, r) in roams.iter_mut().enumerate() {
            let at = match g.all[k].own {
                Some(p) => p,
                None => continue,
            };
            if let Some(q) = last[k] {
                way[k] += horde::flat(&at, &q);
            }
            last[k] = Some(at);
            if horde::flat(&at, &r.was) > 100.0 {
                r.was = at;
                r.since = now;
            } else if now > r.since + 1.5 && now > r.back + 1.5 {
                r.back = now + 1.5;
                r.aside = if (turns + k as u32) % 2 == 0 { 255 } else { 0 };
            }
            if now > r.back && (turns + (k as u32) * 7) % 30 == 0 {
                r.aside = [64, 128, 128, 192][((turns / 30 + k as u32) % 4) as usize];
            }
            g.all[k].keys = (if now < r.back { 0 } else { 255 }, r.aside, 0, 0);
        }
        g.run(0.1);
    }
    let all: f64 = way.iter().sum();
    let least = way.iter().fold(1.0e12_f64, |a, &b| a.min(b));
    check.line(all * 0.03 / seconds / (way.len() as f64) > 3.0, &format!("they drive: {:.0} m in all in {:.0} s, {:.1} m/s each in the mean, the least of them {:.0} m", all * 0.03, seconds, all * 0.03 / seconds / (way.len() as f64), least * 0.03));
    check.line(g.all.iter().all(|w| !w.closed), "every line holds");
    end(&check);
}

pub fn part(world: World, stamp: u32, args: &[String]) {
    let a = |n: usize| args[n].as_str();
    match a(0) {
        "carry" => carry(world, a(1), a(2), &args[3..]),
        "fifth" => fifth(a(1)),
        "keep" => keep(stamp, a(1), a(2), a(3), a(4)),
        "back" => back(world, stamp, a(1), a(2), a(3), a(4)),
        "beside" => beside(world, stamp, a(1), a(2), a(3)),
        "heard" => heard(stamp, a(1), a(2), a(3)),
        "drivers" => drivers(stamp, a(1), a(2), a(3), a(4).parse().unwrap_or(40.0)),
        "fill" => fill(world, a(1), a(2), a(3)),
        "room" => room(stamp, a(1), a(2), a(3)),
        "again" => again(stamp, a(1), a(2), a(3)),
        "driver" => driver(stamp, a(1), a(2), a(3)),
        "runs" => runs(world, stamp, a(1), a(2), a(3)),
        "cyclist" => cyclist(stamp, a(1), a(2), a(3)),
        _ => {
            println!("no such part of netwalk wheels: {}", a(0));
            std::process::exit(2);
        }
    }
}
