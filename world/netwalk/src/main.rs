// netwalk - scripted players against a running worldserver (docs/design/multiplayer.md), without a picture: the game's own prediction (worldlib's led.rs),
// its own session (world/netplay) and its own socket (fangnet), with a delay on the way there and back. They come to the island, walk about by dice, walk
// into one house, take what is in a cupboard there, lose their line, and cheat. tools/check-together.sh runs it.
//   netwalk way X Y Z [X Y Z]...     see print_ways
//   netwalk cupboards X Y Z [X Y Z]...     see print_cupboards
//   netwalk URL WORD KEPT [DELAY JITTER]   milliseconds each way, 100 and 40 if not given. PASS / FAIL lines, "ALL PASS" last, exit status 1 on a failure.
//                                    KEPT: a file for what has to be so still when the server has been started again,
//   netwalk back URL WORD KEPT       which this looks at
//   netwalk again URL WORD           on a server with --sooner 540: what comes back when nobody is near, and only then (ground.rs)
//   netwalk window-save IN OUT, window URL WORD [ACTIONS]   what the inventory window asks of the server, see window.rs
//   netwalk restamp IN OUT          OUT is IN (a save of format 6, tools/fixtures/save6-vehicles.bin) with this island's stamp and vehicles; OUT.was: what it says of them
//   netwalk come URL WORD KEPT [PLAYERS [full]], carry SAVE KEPT, climb URL WORD KEPT [DELAY JITTER]   up a ladder and down again, see ladder.rs
//   netwalk rides-carry SAVE KEPT, rides URL WORD KEPT [DELAY JITTER]   cars and bicycles (after `come` with four), see rides.rs
//   netwalk loose-carry SAVE KEPT, loose URL WORD KEPT [DELAY JITTER]   fences, stuck and waiting cars (after `come` with seven), see loose.rs
//   netwalk wheels PART ...   drivers who do not go ahead of the server: what it saves of cars and bicycles, and what zombies make of them, see wheels.rs
//   netwalk airmen carry SAVE KEPT, airmen fly URL WORD KEPT   aircraft and jumps (after `come` with eight), see airmen.rs
//   netwalk air-carry SAVE KEPT   the first four beside an An-2 (after `come` with four), for tools/check-online-vehicles.mjs
//   netwalk airmen keep URL WORD KEPT OUT, airmen back URL WORD KEPT OUT   killed while one flies and one falls (after `come` with five)
//   netwalk crews carry SAVE KEPT, crews run URL WORD KEPT   boats and the ferry (after `come` with nine), see crews.rs; crews keep|back URL WORD KEPT OUT
//   netwalk boatlive URL WORD KEPT row|ferry   the game itself rows and takes the ferry off (after `crews carry`), see boatlive.rs
//   netwalk airlive URL WORD KEPT plane|heli   the game itself flies and jumps on the server (after `come` with five, `airmen carry`), see airlive.rs
//   netwalk air [keys|circuit|circuit-bad|jumps|wrong|handover]   aircraft, jumps and parachutes, with a stand-in for the server, see air.rs
//   netwalk towns SAVE KEPT TOWN...  puts the players who have come into towns (0 is the nearest), and there
//   netwalk fists PART URL WORD KEPT DEAD   who is caught, and whom a fist kills, see standin.rs
//   netwalk horde URL WORD KEPT FOLK, horde-again URL WORD KEPT FOLK, killed URL WORD KEPT DEAD SECRET, dead URL WORD KEPT DEAD, pace URL WORD KEPT FILE, full URL WORD KEPT SECONDS   what the zombies do, see horde.rs

mod air;
mod airlive;
mod boatlive;
mod airmen;
mod crews;
mod ground;
mod horde;
mod ladder;
mod loose;
mod loot;
mod rides;
mod standin;
mod wheels;
mod window;

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fangnet::{Socket, State};
use netplay::clock::Clock;
use netplay::{Player, Session, Stage};
use wire_rs::ask::{self, Ask};
use wire_rs::tell::{self, Tell};
use worldlib::character::{Character, BODY_RADIUS, SPRINT_SPEED};
use worldlib::doors::DoorAt;
use worldlib::doors::DoorRecord;
use worldlib::doorways::{in_door, DoorLeft, DoorName, Seeker, OPEN};
use worldlib::game::SEEDS;
use worldlib::housewalk::to_world;
use worldlib::led::{Led, Wish};
use worldlib::obstacle::Obstacle;
use worldlib::shelves::Shelves;
use worldlib::walker::{self, Press};
use worldlib::world::World;

const VIEW: i32 = 4;
const PLAYERS: usize = 8;
const HASTE: f32 = 1.15; // how much too long the frames of one player are told
const WELCOME: u8 = 1; // the first byte of that message
const MOVED: u8 = 16;
const CELL: f64 = 10.0; // of the grid that a way is looked for on
const HURRY: f64 = 6.0; // seconds that one cheats for
const HELD_UP: f64 = 0.04; // seconds of a quarter of one: times are not judged when a program here waited for a processor for so long

struct Dice {
    s: u64,
}

impl Dice {
    fn next(&mut self) -> u32 {
        self.s = self.s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.s >> 33) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }
}

// How long the threads of a process were ready to run and had to wait for a processor, seconds in all.
fn waited(process: &str) -> f64 {
    let mut sum = 0.0;
    if let Ok(list) = std::fs::read_dir(format!("/proc/{}/task", process)) {
        for t in list.flatten() {
            let line = std::fs::read_to_string(t.path().join("schedstat")).unwrap_or_default();
            sum += line.split(' ').nth(1).and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.0) * 1.0e-9;
        }
    }
    sum
}

struct Check {
    failures: u32,
    unjudged: u32,
    from: Instant,                    // what is looked at now began then
    late: Arc<Mutex<Vec<(Instant, f64)>>>, // when a program here had to wait for a processor, and for how many seconds
}

impl Check {
    // With a thread that looks 200 times a second how long the server (its process: NETWALK_SERVER) and this program were ready to run and no processor
    // was free for them, which Linux counts, and how much too late it woke up itself (the whole machine may have stood still). Then what is said about times
    // is about the machine. A server that is slow by its own work does not wait for a processor: that still fails.
    fn new() -> Check {
        let late = Arc::new(Mutex::new(Vec::new()));
        let to = late.clone();
        let mut of = vec![std::process::id().to_string()];
        of.extend(std::env::var("NETWALK_SERVER"));
        std::thread::spawn(move || {
            let mut before = [f64::MAX; 2];
            loop {
                let was = Instant::now();
                std::thread::sleep(Duration::from_millis(5));
                let mut more = was.elapsed().as_secs_f64() - 0.005;
                for (n, id) in of.iter().enumerate() {
                    let waited = waited(id);
                    more = more.max(waited - before[n]);
                    before[n] = waited;
                }
                if more > 0.0001 {
                    to.lock().unwrap().push((Instant::now(), more));
                }
            }
        });
        Check { failures: 0, unjudged: 0, from: Instant::now(), late: late }
    }

    fn begin(&mut self) {
        self.from = Instant::now();
    }

    // How long one of them waited in the worst quarter of a second since then. (It comes in many short pieces.)
    fn held_up(&self) -> f64 {
        let late = self.late.lock().unwrap();
        let (mut most, mut sum, mut first) = (0.0_f64, 0.0, 0);
        for l in late.iter() {
            sum += if l.0 >= self.from { l.1 } else { 0.0 };
            while l.0.duration_since(late[first].0).as_secs_f64() > 0.25 {
                sum -= if late[first].0 >= self.from { late[first].1 } else { 0.0 };
                first += 1;
            }
            most = most.max(sum);
        }
        most
    }

    // One that a machine without time to spare breaks, too.
    fn timed(&mut self, ok: bool, what: &str) {
        let most = self.held_up();
        if ok || most < HELD_UP {
            return self.line(ok, what);
        }
        self.not_judged(&format!("{} (no processor was free for {:.0} ms of a quarter of a second)", what, most * 1000.0));
    }

    fn not_judged(&mut self, what: &str) {
        println!("NOT JUDGED {}", what);
        self.unjudged += 1;
    }

    // The last line, and the exit status: 1 on a failure, 3 when only something was not judged.
    fn end(&self) {
        if self.failures > 0 {
            println!("{} FAILED", self.failures);
            std::process::exit(1);
        }
        if self.unjudged > 0 {
            println!("{} NOT JUDGED", self.unjudged);
            std::process::exit(3);
        }
        println!("ALL PASS");
    }

    fn line(&mut self, ok: bool, what: &str) {
        println!("{} {}", if ok { "PASS" } else { "FAIL" }, what);
        if !ok {
            self.failures += 1;
        }
    }
}

// One way of the line: messages arrive a while later, unevenly, but in order.
struct Pipe {
    queue: VecDeque<(f64, Vec<u8>)>,
    last: f64,
}

impl Pipe {
    fn new() -> Pipe {
        Pipe { queue: VecDeque::new(), last: 0.0 }
    }
    fn put(&mut self, now: f64, late: f64, m: Vec<u8>) {
        self.last = self.last.max(now + late);
        self.queue.push_back((self.last, m));
    }
    fn get(&mut self, now: f64) -> Option<Vec<u8>> {
        match self.queue.front() {
            Some(q) if q.0 <= now => self.queue.pop_front().map(|q| q.1),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Task {
    Stand,
    Wander,
    Follow,
    Keep, // what is pressed stays pressed
    // cheats: three inputs for every one, and inputs of nonsense
    Hurry,
    Babble,
}

struct Client {
    socket: Option<Socket>,
    session: Session,
    led: Led,
    body: Character,
    up: Pipe,
    down: Pipe,
    held_until: f64, // the line stands still until then
    task: Task,
    press: Press,
    left: u32,
    swing: i32,
    way: VecDeque<(f64, f64)>,
    trail: Vec<(f64, [f64; 3])>, // where it was drawn, and when
    closed: String,
    first: Option<[f64; 3]>, // where it arrived
    left_heard: Vec<u16>,
    came_heard: Vec<u16>,
    cheat_seq: u32,
    way_told: f64, // how far the figure has gone as the server tells it,
    told: Option<[f64; 3]>,
    hasty: Option<Clock>,
    herds: Option<Vec<horde::Report>>, // what it is told of zombies, if that is kept
    mine: VecDeque<(u32, [f64; 3])>, // ... and then also where it was in the server's last steps
    struck: HashMap<u16, (u8, u32)>, // and how many blows of each other player it has been told of (the last two bits, and all)
    dodges: bool,             // it steps aside for a zombie that draws back for a lunge,
    flees: Option<(f64, u16)>, // until then, that way
    flights: u32,             // and so often it has
    jumps: Vec<f64>,          // when it was told that it is somewhere else now
    waits: Vec<f64>, // inputs not answered yet, each frame
    near: Vec<Obstacle>,
    asked: u32,             // frames until it asks for a door again
    opened: u32,            // doors it has asked to be opened
    fixes: Vec<String>,     // where the server's word was another than its own, and by how much
    full: f64,              // when so many of its inputs were unanswered last that the server lets go of some (WAITING_MOST there)
    let_go: u32,            // corrections right after that: the server had stood still, or the line had
}

impl Client {
    fn new(url: &str, name: &str, word: &str, key: Vec<u8>, stamp: u32) -> Client {
        Client {
            socket: Socket::open(url).ok(),
            session: Session::new(Player { name: name.to_string(), word: word.to_string(), key: key, looks: Vec::new() }, stamp),
            led: Led::new(),
            body: Character::new(),
            up: Pipe::new(),
            down: Pipe::new(),
            held_until: 0.0,
            task: Task::Stand,
            press: netplay::still(0, 16384),
            left: 0,
            swing: 0,
            way: VecDeque::new(),
            trail: Vec::new(),
            closed: String::new(),
            first: None,
            left_heard: Vec::new(),
            came_heard: Vec::new(),
            cheat_seq: 0,
            way_told: 0.0,
            told: None,
            herds: None,
            mine: VecDeque::new(),
            struck: HashMap::new(),
            dodges: false,
            flees: None,
            flights: 0,
            jumps: Vec::new(),
            hasty: None,
            waits: Vec::new(),
            near: Vec::new(),
            asked: 0,
            opened: 0,
            fixes: Vec::new(),
            full: -100.0,
            let_go: 0,
        }
    }

    fn here(&self) -> bool {
        self.session.stage == Stage::Here
    }

    fn place(&self) -> [f64; 3] {
        self.led.feet.place()
    }

    fn cut(&mut self) {
        self.socket = None;
        self.up = Pipe::new();
        self.down = Pipe::new();
        self.session.lost(&mut self.led);
    }

    // A shut door in front is asked to be opened, as E does (worldlib's shared.rs), and once a second again.
    fn open_ahead(&mut self, world: &World) {
        self.asked = self.asked.saturating_sub(1);
        let [x, y, z] = self.place();
        let yaw = walker::angle_of(self.press.yaw);
        let who = Seeker { x: x, y: y, z: z, gaze: yaw, yaw: yaw, struck: None };
        if let Some(u) = who.find(world, 1.0e12, &mut self.near) {
            let name = world.door_name(u.at);
            if !u.open && self.asked == 0 {
                self.asked = 80;
                self.opened += 1;
                self.led.wishes.push(Wish::Door { name: name, open: true });
            }
        }
    }

    // Who is told of zombies looks at them, and steps aside.
    fn heeds(&mut self, now: f64, m: &[u8], world: &World) {
        if let Some(Tell::Now { step, own, others, .. }) = tell::read(m) {
            self.mine.push_back((step, [f64::from_bits(own.x), f64::from_bits(own.y), f64::from_bits(own.z)]));
            if self.mine.len() > 9000 {
                self.mine.pop_front();
            }
            for o in others.iter() {
                let count = ((o.state as u16 / worldlib::standin::COUNTS as u16) % 4) as u8;
                let s = self.struck.entry(o.who).or_insert((count, 0));
                s.1 += ((count + 4 - s.0) % 4) as u32;
                s.0 = count;
            }
        }
        if m[0] != horde::HERD {
            return;
        }
        let r = horde::Report::of(now, m);
        let me = self.place();
        if self.dodges && self.led.placed && self.flees.is_none() && r.list.iter().any(|z| standin::is_threat(z, &me)) {
            self.flees = Some((now + 0.7, standin::aside(world, me, &r.list, &mut self.near)));
            self.flights += 1;
        }
        if let Some(h) = self.herds.as_mut() {
            h.push(r);
        }
    }

    fn think(&mut self, now: f64, dice: &mut Dice, world: &World) {
        if let Some((until, yaw)) = self.flees {
            if now < until && self.led.placed {
                self.press = Press { ahead: 255, aside: 128, held: walker::SPRINT, yaw: yaw, pitch: 16384 };
                return;
            }
            self.flees = None;
        }
        match self.task {
            Task::Stand => self.press = netplay::still(self.press.yaw, 16384),
            Task::Keep => {}
            Task::Wander | Task::Babble => {
                if self.left == 0 {
                    self.left = 10 + dice.below(90);
                    self.swing = (dice.below(500) as i32) - 250;
                    self.press.ahead = [255, 255, 255, 255, 200, 128, 0, 60][dice.below(8) as usize];
                    self.press.aside = [128, 128, 128, 128, 255, 0, 170, 90][dice.below(8) as usize];
                    self.press.held = [0, 0, walker::SPRINT, walker::SPRINT, walker::SNEAK, walker::FACE, walker::SPRINT | walker::FACE, 0][dice.below(8) as usize];
                }
                self.left -= 1;
                self.press.yaw = ((self.press.yaw as i32) + self.swing) as u32 as u16;
            }
            Task::Follow => {
                let p = self.place();
                self.open_ahead(world);
                while self.way.len() > 1 && (self.way[0].0 - p[0]).hypot(self.way[0].1 - p[1]) < 14.0 {
                    self.way.pop_front();
                }
                match self.way.front() {
                    Some(&(x, y)) if (x - p[0]).hypot(y - p[1]) > 8.0 => {
                        let yaw = (-(x - p[0])).atan2(-(y - p[1])) as f32;
                        let far = self.way.len() > 12;
                        self.press = Press { ahead: if far { 255 } else { 178 }, aside: 128, held: if far { walker::SPRINT } else { 0 }, yaw: walker::turn_of(yaw), pitch: 16384 };
                    }
                    _ => self.press = netplay::still(self.press.yaw, 16384),
                }
            }
            Task::Hurry => {} // (straight on: clear_run has said which way)
        }
    }

    fn go(&mut self, now: f64, mut dt: f32, world: &mut World, spare: &mut World, dice: &mut Dice, delay: f64, jitter: f64) {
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
            if state == State::Closed && self.closed.is_empty() {
                self.closed = format!("closed: {}", s.why());
            }
        }
        if self.led.waiting() >= 12 {
            self.full = now;
        }
        if now >= self.held_until {
            while let Some(m) = self.down.get(now) {
                match m[0] {
                    3 => self.came_heard.push(m[1] as u16 | (m[2] as u16) << 8),
                    4 => self.left_heard.push(m[1] as u16 | (m[2] as u16) << 8),
                    MOVED => self.jumps.push(now),
                    _ => {}
                }
                if self.herds.is_some() {
                    self.heeds(now, &m, world);
                }
                let (was, had) = (self.led.corrected, self.led.worst);
                self.led.worst = 0.0;
                // (a new line forgets the doors; but here they all have one world, and somebody else may just stand in an open one)
                let theirs: &mut World = if m[0] == WELCOME { &mut *spare } else { &mut *world };
                if !self.session.hear(&m, &mut self.led, theirs, &mut self.body) {
                    self.closed = String::from("a message that is not understood");
                }
                if self.led.corrected > was {
                    let queued = now - self.full < 1.0;
                    self.let_go += queued as u32;
                    let p = self.place();
                    let door = nearest_door(world, p).map_or(String::from("no door"), |(d, at)| format!("a door {:.1} m off, state {}", d * 0.03, world.door_left(at).state));
                    self.fixes.push(format!("{} at {:.2} s by {:.3} m, ahead {} aside {} held {}, speed {:.0}, {} inputs unanswered, {}{}", self.session.player.name, now, self.led.worst * 0.03, self.press.ahead, self.press.aside, self.press.held, self.led.shown().speed, self.led.waiting(), door, if queued { ", after 12 and more of them" } else { "" }));
                }
                self.led.worst = self.led.worst.max(had);
                if self.led.placed && (self.task == Task::Hurry || self.task == Task::Babble) {
                    let p = self.place();
                    let q = self.told.unwrap_or(p);
                    self.way_told += (p[0] - q[0]).hypot(p[1] - q[1]);
                    self.told = Some(p);
                }
                if self.first.is_none() && self.led.placed {
                    self.first = Some(self.place());
                }
            }
        }
        if self.task == Task::Hurry || self.task == Task::Babble {
            // a client that has no prediction and does not keep to the clock
            if self.here() {
                for _k in 0..if self.task == Task::Hurry { 3 } else { 1 } {
                    self.cheat_seq += 1;
                    let mut a = Ask::Step { seq: self.cheat_seq, ahead: 255, aside: 128, held: walker::SPRINT, yaw: self.press.yaw, pitch: 0, turn: 0 };
                    if self.task == Task::Babble {
                        a = Ask::Step { seq: dice.next(), ahead: dice.next() as u8, aside: dice.next() as u8, held: dice.next() as u16, yaw: dice.next() as u16, pitch: dice.next() as u16, turn: 0 };
                    }
                    self.up.put(now, 0.0, ask::write(&a));
                }
            }
            self.led.out.clear();
        } else {
            let press = self.press;
            // one of them has frames whose times add up to more than went by, as a game's do that evens them out
            let told = if self.hasty.is_some() { dt * HASTE } else { dt };
            if let Some(c) = self.hasty.as_mut() {
                dt = c.frame(told);
                self.led.rate = if told > 0.0 { dt / told } else { 1.0 };
            }
            self.led.advance(world, &mut self.body, &press, told);
            if self.led.placed {
                self.waits.push(self.led.waiting() as f64);
                let [x, y, _] = self.place();
                self.led.shelves.wait(told);
                self.led.shelves.keep(world, x, y);
                self.led.shelves.swing(world, told as f64);
            }
        }
        self.session.advance(&mut self.led, dt);
        for m in self.session.post() {
            self.up.put(now, late(dice), m);
        }
        if now >= self.held_until {
            if let Some(s) = self.socket.as_mut() {
                if state == State::Open {
                    while let Some(m) = self.up.get(now) {
                        s.send(&m);
                    }
                }
            }
        }
        if self.led.placed {
            self.trail.push((now, self.led.shown().at));
        }
    }
}

struct Stage3 {
    world: World,
    spare: World, // with nothing in it, for what would change everybody's
    clients: Vec<Client>,
    dice: Dice,
    from: Instant,
    last: f64,
    delay: f64,
    jitter: f64,
    off: Vec<f64>, // how far from its own way each other figure was drawn, game units
    ago: Vec<f64>, // and how long ago it had been there
    drawn: HashMap<(usize, u16), (f64, [f64; 3])>, // where the first had the second drawn last, and when
    going: u32,    // looks at one that goes along,
    jerks: u32,    // ... and those in which it stood or leapt
    both_in: u32,  // frames with two of them in one house, each drawn there by the other
}

impl Stage3 {
    fn new(world: World, delay: f64, jitter: f64) -> Stage3 {
        Stage3 { world: world, spare: World::for_many(SEEDS[walker::SEED], 1), clients: Vec::new(), dice: Dice { s: 77 }, from: Instant::now(), last: 0.0, delay: delay, jitter: jitter, off: Vec::new(), ago: Vec::new(), drawn: HashMap::new(), going: 0, jerks: 0, both_in: 0 }
    }

    fn now(&self) -> f64 {
        self.from.elapsed().as_secs_f64()
    }

    // One frame of everybody.
    fn frame(&mut self, look: bool) {
        std::thread::sleep(Duration::from_millis(12));
        let now = self.now();
        let dt = (now - self.last) as f32;
        self.last = now;
        let mut eyes: Vec<[i32; 2]> = Vec::new();
        for c in self.clients.iter() {
            if c.led.placed {
                eyes.push(c.led.feet.chunk());
            }
        }
        if eyes.is_empty() {
            eyes.push([0, 0]);
        }
        self.world.set_eyes(&eyes);
        for k in 0..self.clients.len() {
            self.clients[k].think(now, &mut self.dice, &self.world);
            self.clients[k].go(now, dt.min(0.1), &mut self.world, &mut self.spare, &mut self.dice, self.delay, self.jitter);
        }
        if !look {
            return;
        }
        // what the players see of each other, against where those were on their own screens
        for a in 0..self.clients.len() {
            if !self.clients[a].here() {
                continue;
            }
            for i in 0..self.clients[a].session.company.list.len() {
                let who = self.clients[a].session.company.list[i].who;
                let shown = match self.clients[a].session.company.shown(i, dt) {
                    Some(s) => s.at,
                    None => continue,
                };
                if let Some(b) = self.clients.iter().find(|c| c.session.who == who && c.here()) {
                    let mut best = (1.0e9, 0.0);
                    for w in b.trail.windows(2).rev().take(120) {
                        // the nearest point of the piece of way between two frames
                        let (p, q) = (w[0].1, w[1].1);
                        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
                        let l = dx * dx + dy * dy;
                        let t = if l > 0.0 { (((shown[0] - p[0]) * dx + (shown[1] - p[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
                        let d = (shown[0] - p[0] - dx * t).hypot(shown[1] - p[1] - dy * t).max((shown[2] - p[2] - (q[2] - p[2]) * t).abs() - 4.0);
                        if d < best.0 - 0.01 {
                            best = (d, now - w[1].0);
                        }
                    }
                    self.off.push(best.0);
                    if b.led.shown().speed > 50.0 {
                        self.ago.push(best.1);
                    }
                    // one that has been going for a while is drawn going too, about as fast, in every frame
                    if let Some(was) = self.drawn.insert((a, who), (now, shown)) {
                        let (mut least, mut most) = (1.0e9f64, 0.0f64);
                        for w in b.trail.windows(2).rev().take_while(|w| now - w[0].0 < 0.9) {
                            let v = (w[1].1[0] - w[0].1[0]).hypot(w[1].1[1] - w[0].1[1]) / (w[1].0 - w[0].0).max(0.001);
                            least = least.min(v);
                            most = most.max(v);
                        }
                        if least > 50.0 && now - was.0 < 0.03 {
                            let v = (shown[0] - was.1[0]).hypot(shown[1] - was.1[1]) / (now - was.0).max(0.001);
                            self.going += 1;
                            if v < 0.3 * least || v > 2.0 * most {
                                self.jerks += 1;
                            }
                        }
                    }
                    let (p, q) = (self.clients[a].place(), b.place());
                    if self.world.indoors(p[0], p[1], p[2] + 1.0) && self.world.indoors(shown[0], shown[1], shown[2] + 1.0) && self.world.indoors(q[0], q[1], q[2] + 1.0) && (p[0] - q[0]).hypot(p[1] - q[1]) < 300.0 {
                        self.both_in += 1;
                    }
                }
            }
        }
    }

    fn run(&mut self, seconds: f64, look: bool) {
        let end = self.now() + seconds;
        while self.now() < end {
            self.frame(look);
        }
    }

    // Until it holds, `most` seconds at the longest.
    fn until(&mut self, most: f64, f: impl Fn(&Stage3) -> bool) -> bool {
        let end = self.now() + most;
        while self.now() < end {
            if f(self) {
                return true;
            }
            self.frame(false);
        }
        f(self)
    }

    // Which of them gets farthest in HURRY seconds of running straight on from where it stands, which way, and how far.
    fn clear_run(&mut self, who: &[usize]) -> (usize, u16, f64) {
        let mut best = (who[0], 0, -1.0);
        for &k in who {
            let from = self.clients[k].place();
            self.settle_round(from[0], from[1], 2);
            for n in 0..16u16 {
                let press = Press { ahead: 255, aside: 128, held: walker::SPRINT, yaw: n * 4096, pitch: 0 };
                let c = &mut self.clients[k];
                let mut feet = c.led.feet;
                for _ in 0..(HURRY / walker::STEP as f64) as u32 {
                    walker::walk(&self.world, &mut c.body, &mut feet, &press, &mut c.near);
                }
                let p = feet.place();
                let far = (p[0] - from[0]).hypot(p[1] - from[1]);
                if far > best.2 {
                    best = (k, press.yaw, far);
                }
            }
        }
        best
    }

    fn settle_round(&mut self, x: f64, y: f64, reach: i32) {
        let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
        let mut eyes = Vec::new();
        for dy in -reach..reach + 1 {
            for dx in -reach..reach + 1 {
                eyes.push([cx + dx, cy + dy]);
            }
        }
        self.world.set_eyes(&eyes);
        for e in eyes.iter() {
            self.world.settle(e[0], e[1], 1);
        }
    }
}

fn percentile(v: &mut Vec<f64>, share: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * share) as usize]
}

// A way on foot from `from` to `to`, on a grid of CELL, between everything that stops a walker, doors and rooms included.
fn way(world: &World, from: [f64; 3], to: (f64, f64)) -> Option<VecDeque<(f64, f64)>> {
    way_to_floor(world, from, to, None)
}

// The same, to the floor at that height (else one may end over or under what it leads to).
fn way_to_floor(world: &World, from: [f64; 3], to: (f64, f64), floor: Option<f64>) -> Option<VecDeque<(f64, f64)>> {
    way_within(world, from, to, floor, 1_500_000)
}

// The same, after a look at no more than so many places.
fn way_within(world: &World, from: [f64; 3], to: (f64, f64), floor: Option<f64>, most: u32) -> Option<VecDeque<(f64, f64)>> {
    let mut near: Vec<Obstacle> = Vec::new();
    let at = |c: (i32, i32)| (from[0] + (c.0 as f64) * CELL, from[1] + (c.1 as f64) * CELL);
    let goal = (((to.0 - from[0]) / CELL).round() as i32, ((to.1 - from[1]) / CELL).round() as i32);
    let mut seen: HashMap<(i32, i32), (f64, (i32, i32), u32)> = HashMap::new();
    let mut open = BinaryHeap::new();
    let guess = |c: (i32, i32)| (((c.0 - goal.0) as f64).hypot((c.1 - goal.1) as f64) * 10.0) as u32;
    seen.insert((0, 0), (from[2], (0, 0), 0));
    open.push(Reverse((guess((0, 0)), 0u32, (0, 0))));
    let mut looked = 0;
    while let Some(Reverse((_, cost, c))) = open.pop() {
        if (c.0 - goal.0).abs() <= 1 && (c.1 - goal.1).abs() <= 1 && floor.map_or(true, |f| (seen[&c].0 - f).abs() < 20.0) {
            let mut list = VecDeque::new();
            let mut c = c;
            while c != (0, 0) {
                list.push_front(at(c));
                c = seen[&c].1;
            }
            return Some(list);
        }
        if seen[&c].2 < cost {
            continue;
        }
        looked += 1;
        if looked > most {
            return None;
        }
        let z = seen[&c].0;
        for d in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let n = (c.0 + d.0, c.1 + d.1);
            let cost = cost + if d.0 != 0 && d.1 != 0 { 14 } else { 10 };
            if let Some(s) = seen.get(&n) {
                if s.2 <= cost {
                    continue;
                }
            }
            let (x, y) = at(n);
            let nz = world.stand(x, y, z);
            let (mut px, mut py) = (x, y);
            if (nz - z).abs() > 14.0 || world.water_over(x, y) > 5.0 || world.collide_circle(&mut px, &mut py, BODY_RADIUS + 1.0, nz, &mut near) {
                continue;
            }
            seen.insert(n, (nz, c, cost));
            open.push(Reverse((cost + guess(n), cost, n)));
        }
    }
    None
}

// netwalk way X Y Z [X Y Z]...: ways for players who stand at those places, one a line, into the house that is nearest to the first of them, for a
// check that steers players of its own (tools/check-online.mjs). The points of a way are x,y with blanks between.
fn print_ways(world: World, numbers: &[String]) {
    let n: Vec<f64> = numbers.iter().filter_map(|s| s.parse().ok()).collect();
    let mut s = Stage3::new(world, 0.0, 0.0);
    s.settle_round(n[0], n[1], 7);
    open_all(&mut s.world);
    let from: Vec<[f64; 3]> = n.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
    for h in houses_near(&s.world, from[0]).iter().take(12) {
        for d in SPOTS {
            let ways: Vec<_> = from.iter().filter_map(|&p| way(&s.world, p, (h.1 + d.0, h.2 + d.1))).collect();
            if ways.len() == from.len() {
                for w in ways.iter() {
                    println!("{}", w.iter().map(|p| format!("{:.0},{:.0}", p.0, p.1)).collect::<Vec<_>>().join(" "));
                }
                return;
            }
        }
    }
    println!("no way");
    std::process::exit(1);
}

// netwalk cupboards X Y Z [X Y Z]...: for players who stand in one house at those places, up to ten of its fronts that open, the nearest to the first of
// them first, and then the same of the houses round it, on the floor that one comes in on. A line for each: the middle of the front, then a way for each
// player from where it would stand at the front before (the first line: from the places given), all as x,y with blanks between and " | " between the ways.
// What lies in them is only for the server to say.
fn print_cupboards(world: World, numbers: &[String]) {
    let n: Vec<f64> = numbers.iter().filter_map(|s| s.parse().ok()).collect();
    let mut s = Stage3::new(world, 0.0, 0.0);
    s.settle_round(n[0], n[1], 3);
    open_all(&mut s.world);
    let mut at: Vec<[f64; 3]> = n.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
    let mut shelves = Shelves::new(0);
    for _ in 0..40 {
        shelves.keep(&s.world, n[0], n[1]);
    }
    shelves.houses.sort_by(|a, b| {
        let far = |l: (u64, u64)| (f64::from_bits(l.0) - n[0]).hypot(f64::from_bits(l.1) - n[1]);
        far(a.lot()).partial_cmp(&far(b.lot())).unwrap()
    });
    let mut told = 0;
    for (nth, h) in shelves.houses.iter().enumerate() {
        let floor = if nth == 0 { n[2] } else { h.openings.iter().map(|o| o.z).fold(f64::MAX, f64::min) };
        let from = (at[0][0], at[0][1]);
        let mut fronts: Vec<(f64, f64, f64, f64, f64)> = Vec::new();
        for o in h.openings.iter().filter(|o| (o.z - floor).abs() < 20.0) {
            let (x, y, _) = o.handle();
            fronts.push(((x - from.0).hypot(y - from.1), x, y, o.fx, o.fy));
        }
        fronts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let (mut here, mut none) = (0, 0);
        for f in fronts.iter() {
            // (side by side before it)
            let spots: Vec<(f64, f64)> = (0..at.len()).map(|k| { let aside = 16.0 * (k as f64) - 8.0 * (at.len() - 1) as f64; (f.1 + f.3 * 28.0 - f.4 * aside, f.2 + f.4 * 28.0 + f.3 * aside) }).collect();
            let ways: Vec<_> = (0..at.len()).map_while(|k| way_within(&s.world, at[k], spots[k], Some(floor), 200_000)).collect();
            if ways.len() < at.len() {
                // (a house that there is no way into)
                none += 1;
                if here == 0 && none == 3 {
                    break;
                }
                continue;
            }
            here += 1;
            told += 1;
            let line: Vec<String> = ways.iter().map(|w| w.iter().map(|p| format!("{:.0},{:.0}", p.0, p.1)).collect::<Vec<_>>().join(" ")).collect();
            println!("{:.0},{:.0} | {}", f.1, f.2, line.join(" | "));
            for k in 0..at.len() {
                if let Some(p) = ways[k].back() {
                    at[k] = [p.0, p.1, s.world.stand(p.0, p.1, floor)];
                }
            }
            if here == 10 {
                break;
            }
        }
    }
    if told == 0 {
        println!("no cupboard");
        std::process::exit(1);
    }
}

// Every door that there is, open: a way through doors is one that somebody can go who opens them.
fn nearest_door(world: &World, p: [f64; 3]) -> Option<(f64, DoorAt)> {
    let mut best: Option<(f64, DoorAt)> = None;
    for i in 0..world.slots.len() {
        for k in 0..world.slots[i].open.len() {
            for n in 0..world.slots[i].open[k].doors.len() {
                let at = DoorAt { slot: i, house: k, n: n };
                let b = world.door_middle(at);
                let d = (b.0 - p[0]).hypot(b.1 - p[1]);
                if best.as_ref().map_or(true, |o| d < o.0) {
                    best = Some((d, at));
                }
            }
        }
    }
    best
}

// One walks into a doorway and asks for the door to be shut, and asks again once it has walked back out: whether it stayed open, and whether it is
// shut then. None: nobody has a way into one.
fn in_doorway(s: &mut Stage3) -> Option<(bool, bool)> {
    for c in s.clients.iter_mut() {
        c.task = Task::Stand;
    }
    s.run(1.0, false);
    let as_is = open_all(&mut s.world);
    let mut found = None;
    'who: for k in 0..PLAYERS {
        let p = s.clients[k].place();
        let mut doors: Vec<(f64, DoorName, (f64, f64))> = Vec::new();
        for i in 0..s.world.slots.len() {
            for h in 0..s.world.slots[i].open.len() {
                for n in 0..s.world.slots[i].open[h].doors.len() {
                    let at = DoorAt { slot: i, house: h, n: n };
                    let b = s.world.door_middle(at);
                    let d = (b.0 - p[0]).hypot(b.1 - p[1]);
                    // (nobody else in it, or it would not be shut on them)
                    let free = s.clients.iter().all(|c| { let q = c.place(); !in_door(&s.world, at, q[0], q[1], q[2], BODY_RADIUS + 14.0) });
                    if free && d > 80.0 && d < 1500.0 {
                        doors.push((d, s.world.door_name(at), (b.0, b.1)));
                    }
                }
            }
        }
        doors.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for (_, name, to) in doors.into_iter().take(4) {
            if let Some(w) = way(&s.world, p, to) {
                // (one of another floor lies over or under the end of that way)
                let z = w.iter().fold(p[2], |z, q| s.world.stand(q.0, q.1, z));
                if s.world.door_named(&name).map_or(false, |at| in_door(&s.world, at, to.0, to.1, z, BODY_RADIUS - 1.0)) {
                    found = Some((k, p, name, to, w));
                    break 'who;
                }
            }
        }
    }
    put_back(&mut s.world, as_is);
    let (k, from, name, to, mut w) = found?;
    w.push_back(to);
    s.last = s.now();
    s.clients[k].way = w;
    s.clients[k].task = Task::Follow;
    let within = |s: &Stage3, r: f64| {
        let p = s.clients[k].place();
        s.world.door_named(&name).map_or(false, |at| in_door(&s.world, at, p[0], p[1], p[2], r))
    };
    let open = |s: &Stage3| s.world.door_named(&name).map_or(false, |at| s.world.door_left(at).state & OPEN != 0);
    if !s.until(25.0, |s| s.clients[k].way.len() < 2 && s.clients[k].led.shown().speed < 1.0 && within(s, BODY_RADIUS - 1.0) && open(s)) {
        println!("     {} has not come to stand in the doorway: {:?}, {:?} of {:?}", k, s.clients[k].place(), s.clients[k].way.front(), to);
        return Some((false, false));
    }
    s.clients[k].task = Task::Stand;
    s.run(0.5, false);
    s.clients[k].led.wishes.push(Wish::Door { name: name, open: false });
    s.run(1.5, false);
    let stays = open(s) && within(s, BODY_RADIUS - 1.0);
    let back = way(&s.world, s.clients[k].place(), (from[0], from[1]))?;
    s.last = s.now();
    s.clients[k].way = back;
    s.clients[k].task = Task::Follow;
    s.until(10.0, |s| !within(s, BODY_RADIUS + 14.0));
    s.clients[k].task = Task::Stand;
    s.run(0.5, false);
    s.clients[k].led.wishes.push(Wish::Door { name: name, open: false });
    s.run(1.5, false);
    let shuts = !open(s);
    // (and all the way back: what comes next wants two of them in one house)
    s.clients[k].task = Task::Follow;
    s.until(10.0, |s| s.clients[k].way.len() < 2 && s.clients[k].led.shown().speed < 1.0);
    s.clients[k].task = Task::Stand;
    Some((stays, shuts))
}

// Every door open, only to find ways; put_back leaves them as they were, and the list of those that are not as they were made.
type Doors = (Vec<(DoorName, DoorLeft)>, Vec<DoorRecord>);

fn open_all(world: &mut World) -> Doors {
    let mut were = Vec::new();
    for i in 0..world.slots.len() {
        for k in 0..world.slots[i].open.len() {
            for n in 0..world.slots[i].open[k].doors.len() {
                let at = DoorAt { slot: i, house: k, n: n };
                were.push((world.door_name(at), world.door_left(at)));
            }
        }
    }
    let list = world.doors.list.clone();
    for (name, was) in were.iter() {
        world.leave_door(name, &DoorLeft { state: was.state | OPEN, ..*was });
    }
    (were, list)
}

fn put_back(world: &mut World, (were, list): Doors) {
    for (name, was) in were.iter() {
        world.leave_door(name, was);
    }
    world.doors.list = list;
}

// In words, to compare: a bag, and what is known of a house.
fn bag_of(c: &Client) -> String {
    c.led.bag.list.iter().map(|e| format!("{}.{}.{}:{}x{}", e.place, e.x, e.y, e.item, e.count)).collect::<Vec<_>>().join(" ")
}

fn house_of(c: &Client, lot: loot::Lot) -> String {
    match c.led.shelves.known(lot) {
        Some((seed, marks)) => format!("{} {} {} {}", lot.0, lot.1, seed, marks.iter().map(|m| format!("{}:{}", m.0, m.1)).collect::<Vec<_>>().join(" ")),
        None => String::new(),
    }
}

// netwalk back URL WORD KEPT: the server has been started again. Who comes back with the key stands where it stood, and the doors are as they were.
fn back(world: World, stamp: u32, url: &str, word: &str, kept: &str) {
    let mut check = Check::new();
    let text = std::fs::read_to_string(kept).unwrap();
    let mut lines = text.lines();
    let own: Vec<&str> = lines.next().unwrap().split(' ').collect();
    let key: Vec<u8> = (0..16).map(|i| u8::from_str_radix(&own[1][2 * i..2 * i + 2], 16).unwrap()).collect();
    let at: Vec<f64> = own[2..5].iter().map(|v| v.parse().unwrap()).collect();
    let mut s = Stage3::new(world, 20.0, 5.0);
    s.clients.push(Client::new(url, "P0", word, key, stamp));
    let came = s.until(20.0, |s| s.clients[0].here());
    s.run(1.0, false);
    let p = s.clients[0].place();
    check.line(came && s.clients[0].session.who == own[0].parse().unwrap() && !s.clients[0].session.new_key, "after a restart of the server the key is still known, and has the same number");
    check.line((p[0] - at[0]).hypot(p[1] - at[1]) < 1.0 && (p[2] - at[2]).abs() < 1.0, "the player stands where it stood");
    let bag = lines.next().unwrap();
    check.line(bag_of(&s.clients[0]) == bag, &format!("with the same in its bag ({})", if bag.is_empty() { "nothing" } else { bag }));
    let house = lines.next().unwrap();
    if !house.is_empty() {
        let n: Vec<u64> = house.split(' ').take(2).map(|v| v.parse().unwrap()).collect();
        s.until(5.0, |s| s.clients[0].led.shelves.known((n[0], n[1])).is_some());
        check.line(house_of(&s.clients[0], (n[0], n[1])) == house, "and what was taken out of the house is gone from it");
    }
    let lies = lines.next().unwrap();
    s.until(5.0, |s| ground::lying_of(&s.clients[0]) == lies);
    check.line(ground::lying_of(&s.clients[0]) == lies, &format!("what was dropped lies there ({})", if lies.is_empty() { "nothing" } else { lies }));
    let mut same = 0;
    let mut doors = 0;
    for l in lines {
        let n: Vec<u64> = l.split(' ').map(|v| v.parse().unwrap()).collect();
        doors += 1;
        same += s.world.doors.list.iter().filter(|d| d.lot_x.to_bits() == n[0] && d.lot_y.to_bits() == n[1] && d.n as u64 == n[2] && d.open as u64 == n[3]).count();
    }
    check.line(doors > 0 && same == doors, &format!("and {} of {} doors are as they were left", same, doors));
    if check.failures > 0 {
        std::process::exit(1);
    }
}

// The middles of the houses round a place that one can go into, the nearest first, each after how far it is.
fn houses_near(world: &World, p: [f64; 3]) -> Vec<(f64, f64, f64)> {
    let mut houses: Vec<(f64, f64, f64)> = Vec::new();
    let (cx, cy) = ((p[0] / 1000.0).floor() as i32, (p[1] / 1000.0).floor() as i32);
    for dy in -5..6 {
        for dx in -5..6 {
            if let Some(i) = world.get(cx + dx, cy + dy) {
                for h in world.slots[i].open.iter() {
                    let q = to_world(&h.spec, h.spec.shift, h.spec.front_b - h.spec.d * 0.5);
                    houses.push(((q.0 - p[0]).hypot(q.1 - p[1]), q.0, q.1));
                }
            }
        }
    }
    houses.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    houses
}

const SPOTS: [(f64, f64); 5] = [(0.0, 0.0), (40.0, 0.0), (-40.0, 0.0), (0.0, 40.0), (0.0, -40.0)]; // round a house's middle

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // (no server, and a world of each player's own: nothing of what follows)
    if args[1] == "air" {
        return air::run(args.get(2));
    }
    let number = |n: usize, or: f64| args.get(n).and_then(|s| s.parse().ok()).unwrap_or(or);
    let mut check = Check::new();
    let mut world = World::for_many(SEEDS[walker::SEED], VIEW);
    world.pictures = false;
    walker::dress(&mut world);
    // (the ways that are looked for here go round the cars and bicycles, as the server has them: nothing of the stamp is in these two)
    if args[1] == "way" {
        world.set_fleet(true);
        return print_ways(world, &args[2..]);
    }
    if args[1] == "cupboards" {
        world.set_fleet(true);
        return print_cupboards(world, &args[2..]);
    }
    let stamp = walker::stamp(&mut world);
    if args[1] == "window-save" {
        return window::save(stamp, &args[2], &args[3]);
    }
    if args[1] == "restamp" {
        return wheels::restamp(&mut world, stamp, &args[2], &args[3]);
    }
    let stamp = walker::sign(stamp, walker::rules(&world));
    // every scripted player's world has the cars and bicycles of the server's (only after the stamp and the rules)
    world.set_fleet(true);
    if args[1] == "rides-carry" {
        return rides::carry(world, &args[2], &args[3]);
    }
    if args[1] == "air-carry" {
        return airmen::by_the_plane(world, &args[2], &args[3]);
    }
    if args[1] == "rides" {
        return rides::run(world, stamp, &args[2], &args[3], &args[4], number(5, 100.0), number(6, 40.0));
    }
    if args[1] == "loose-carry" {
        return loose::carry(world, &args[2], &args[3]);
    }
    if args[1] == "loose" {
        return loose::run(stamp, &args[2], &args[3], &args[4], number(5, 100.0), number(6, 40.0));
    }
    if args[1] == "wheels" {
        return wheels::part(world, stamp, &args[2..]);
    }
    if args[1] == "boatlive" {
        return boatlive::run(stamp, &args[2], &args[3], &args[4], &args[5]);
    }
    if args[1] == "airlive" {
        return airlive::run(stamp, &args[2], &args[3], &args[4], &args[5]);
    }
    if args[1] == "crews" {
        return crews::part(world, stamp, &args[2..]);
    }
    if args[1] == "airmen" {
        return airmen::part(world, stamp, &args[2..]);
    }
    if args[1] == "back" {
        return back(world, stamp, &args[2], &args[3], &args[4]);
    }
    if args[1] == "window" {
        return window::run_check(world, stamp, &args[2], &args[3], number(4, 500.0) as u32);
    }
    if args[1] == "again" {
        return ground::again(world, stamp, &args[2], &args[3]);
    }
    if args[1] == "come" {
        return ladder::come(world, stamp, &args[2], &args[3], &args[4], number(5, 2.0) as usize, args.get(6).is_some());
    }
    if args[1] == "carry" {
        return ladder::carry(world, &args[2], &args[3]);
    }
    if args[1] == "climb" {
        return ladder::climb(world, stamp, &args[2], &args[3], &args[4], number(5, 100.0), number(6, 40.0));
    }
    if args[1] == "towns" {
        return horde::towns(world, &args[2], &args[3], &args[4..]);
    }
    if args[1] == "fists" {
        return standin::part(world, stamp, &args[2], &args[3], &args[4], &args[5], &args[6]);
    }
    if args[1] == "horde" {
        return horde::meet(world, stamp, &args[2], &args[3], &args[4], &args[5]);
    }
    if args[1] == "horde-again" {
        return horde::again(world, stamp, &args[2], &args[3], &args[4], &args[5]);
    }
    if args[1] == "pace" {
        return horde::pace(world, stamp, &args[2], &args[3], &args[4], &args[5]);
    }
    if args[1] == "killed" {
        return horde::killed(world, stamp, &args[2], &args[3], &args[4], &args[5], &args[6]);
    }
    if args[1] == "dead" {
        return horde::dead(world, stamp, &args[2], &args[3], &args[4], &args[5]);
    }
    if args[1] == "full" {
        return horde::full(stamp, &args[2], &args[3], &args[4], number(5, 60.0));
    }
    let (url, word) = (args[1].clone(), args[2].clone());
    let mut s = Stage3::new(world, number(4, 100.0), number(5, 40.0));
    println!("     {} players, {} ms of delay each way, {} more or less", PLAYERS, s.delay, s.jitter);

    // ---- arrival: the first alone, the others when somebody is there
    let mut waits = Vec::new();
    for k in 0..PLAYERS {
        let from = s.now();
        s.clients.push(Client::new(&url, &format!("P{}", k), &word, Vec::new(), stamp));
        if k == 0 {
            s.until(20.0, |s| s.clients[0].here());
            waits.push(s.now() - from);
        } else {
            s.run(0.05, false);
        }
    }
    let from = s.now();
    let all = s.until(20.0, |s| s.clients.iter().all(|c| c.here()));
    waits.push(s.now() - from);
    check.line(all, "everybody is let in and gets a spot");
    if !all {
        for c in s.clients.iter() {
            println!("     {}: who {}, {}", c.session.player.name, c.session.who, c.closed);
        }
        std::process::exit(1);
    }
    println!("     the first after {:.1} s, the last {:.1} s after the others' hello", waits[0], waits[1]);
    let firsts: Vec<[f64; 3]> = s.clients.iter().map(|c| c.first.unwrap()).collect();
    let mut good = true;
    for k in 1..PLAYERS {
        let mut least = 1.0e9_f64;
        for j in 0..PLAYERS {
            if j != k {
                least = least.min((firsts[k][0] - firsts[j][0]).hypot(firsts[k][1] - firsts[j][1]));
            }
        }
        good = good && least < 5100.0;
    }
    let home = walker::landing(&s.world);
    check.line((firsts[0][0] - home.0).hypot(firsts[0][1] - home.1) < 2100.0, "the first by the landing");
    check.line(good, "the others no farther than 150 m from somebody");
    check.line(s.clients.iter().all(|c| c.session.new_key && c.session.player.key.len() == 16), "and everybody has got a key");

    // ---- about by dice
    for c in s.clients.iter_mut() {
        c.task = Task::Wander;
    }
    s.clients[1].hasty = Some(Clock::new());
    s.run(1.0, false);
    for c in s.clients.iter_mut() {
        c.waits.clear();
    }
    let t0 = s.now();
    check.begin();
    s.run(14.0, true);
    s.clients[1].hasty = None;
    s.clients[1].led.rate = 1.0;
    let hasty = percentile(&mut s.clients[1].waits, 0.95);
    let others = percentile(&mut s.clients[2].waits, 0.95);
    println!("     the machine: no processor was free for {:.0} ms of a quarter of a second at worst", check.held_up() * 1000.0);
    check.timed(hasty <= others + 2.0, &format!("frames told {:.0} % too long do not fill the queue: {} inputs unanswered 19 of 20 times at most, {} for another", (HASTE - 1.0) * 100.0, hasty, others));
    let answered: u32 = s.clients.iter().map(|c| c.session.reports).sum();
    let wrong: u32 = s.clients.iter().map(|c| c.led.corrected).sum();
    check.timed(wrong == 0, &format!("of {} answers {} found the figure elsewhere than the client had it", answered, wrong));
    let way_of = |c: &Client| -> f64 { c.trail.windows(2).filter(|w| w[0].0 >= t0).map(|w| (w[1].1[0] - w[0].1[0]).hypot(w[1].1[1] - w[0].1[1])).sum() };
    let ways: f64 = s.clients.iter().map(way_of).sum();
    check.line(ways > 10000.0, &format!("they walked {:.0} m in {:.0} s", ways * 0.03, s.now() - t0));
    let seen = s.off.len();
    let (mid, most) = (percentile(&mut s.off, 0.5), percentile(&mut s.off, 0.999));
    check.timed(seen > 10000 && most < 12.0, &format!("others are drawn on their own way: {:.1} cm off it at most in 999 of 1000 of {} looks, {:.1} in the middle", most * 3.0, seen, mid * 3.0));
    let (a, b) = (percentile(&mut s.ago, 0.5), percentile(&mut s.ago, 0.95));
    let least = 0.05 + 2.0 * s.delay / 1000.0; // the way there and back, and what it takes to draw between two reports
    check.timed(a > least && b < least + 0.5, &format!("as they were {:.0} ms ago, 19 of 20 times less than {:.0} ms", a * 1000.0, b * 1000.0));
    let share = 1000.0 * (s.jerks as f64) / (s.going.max(1) as f64);
    check.timed(s.going > 5000 && share < 100.0, &format!("and go evenly: in {:.1} of 1000 of {} looks at a walking one it stood or leapt", share, s.going));

    // ---- all into one house: the nearest to the first player that has a way in
    for c in s.clients.iter_mut() {
        c.task = Task::Stand;
    }
    s.run(1.5, false);
    let p = s.clients[0].place();
    s.settle_round(p[0], p[1], 6);
    let as_made = s.world.doors.list.is_empty();
    open_all(&mut s.world); // (only to find the ways)
    let houses = houses_near(&s.world, p);
    let mut target = None;
    for h in houses.iter().take(12) {
        // the first spot near its middle that has a way to it
        for d in SPOTS {
            if target.is_none() {
                if let Some(w) = way(&s.world, p, (h.1 + d.0, h.2 + d.1)) {
                    target = Some((h.1 + d.0, h.2 + d.1));
                    s.clients[0].way = w;
                }
            }
        }
    }
    let mut goers = 0;
    if let Some(t) = target {
        // (the last stays out: a cheat needs room to be too fast in)
        s.clients[PLAYERS - 1].task = Task::Wander;
        for k in 0..PLAYERS - 1 {
            if k > 0 {
                let q = s.clients[k].place();
                if (q[0] - t.0).hypot(q[1] - t.1) > 6000.0 {
                    continue;
                }
                match way(&s.world, q, t) {
                    Some(w) => s.clients[k].way = w,
                    None => continue,
                }
            }
            s.clients[k].task = Task::Follow;
            goers += 1;
        }
    }
    s.world.reset_doors();
    check.line(as_made, "nobody has opened a door so far");
    // (looking for the ways took a while, in which nobody sent anything)
    let before = s.clients.iter().map(|c| c.led.corrected).sum::<u32>();
    s.last = s.now();
    check.begin();
    check.line(goers >= 2, &format!("{} houses near; a way into one of them for {} players", houses.len(), goers));
    let inside = |s: &Stage3| s.clients.iter().filter(|c| { let p = c.place(); c.task == Task::Follow && s.world.indoors(p[0], p[1], p[2] + 1.0) && c.way.len() < 6 }).count();
    let got = s.until(25.0, |s| inside(s) >= 2.min(goers));
    s.off.clear();
    s.both_in = 0;
    s.run(4.0, true);
    println!("     {} of them are in it", inside(&s));
    check.line(got && s.both_in > 200, &format!("two and more stand in one house, and each sees the others in there ({} looks)", s.both_in));
    let wrong = s.clients.iter().map(|c| c.led.corrected).sum::<u32>() - before;
    check.timed(wrong == 0, &format!("through the door without a correction ({})", wrong));

    let opened: u32 = s.clients.iter().map(|c| c.opened).sum();
    check.line(opened > 0, &format!("the doors on the way are shut, and are opened for those who ask ({} times)", opened));
    match in_doorway(&mut s) {
        Some((stays, shuts)) => {
            check.line(stays, "a door is not shut on somebody who stands in it");
            check.line(shuts, "and is behind the same one, a step farther");
        }
        None => check.line(false, "a doorway that somebody has a way into"),
    }
    // (what they have asked for on the way is answered before the doors are looked at)
    for c in s.clients.iter_mut() {
        c.task = Task::Stand;
    }
    s.run(1.5, false);
    // doors that are none of their business: behind a wall, or too far away. Each asks for the nearest of those it cannot reach, and for one far off
    let mut asked: Vec<(DoorName, u8)> = Vec::new();
    let mut close = 0;
    for k in 0..PLAYERS {
        let p = s.clients[k].place();
        let mut far: Vec<(f64, DoorName, u8)> = Vec::new();
        for i in 0..s.world.slots.len() {
            for h in 0..s.world.slots[i].open.len() {
                for n in 0..s.world.slots[i].open[h].doors.len() {
                    let at = DoorAt { slot: i, house: h, n: n };
                    if s.world.reaches_door(at, p[0], p[1], p[2], &mut s.clients[k].near) {
                        continue;
                    }
                    let b = s.world.door_middle(at);
                    far.push(((b.0 - p[0]).hypot(b.1 - p[1]), s.world.door_name(at), s.world.door_left(at).state));
                }
            }
        }
        far.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let n = far.len();
        for (j, (d, name, state)) in far.into_iter().enumerate() {
            // (four wait at most)
            if j < 3 || j + 1 == n {
                close += (d < 200.0) as u32;
                s.clients[k].led.wishes.push(Wish::Door { name: name, open: state & OPEN == 0 });
                if !asked.iter().any(|a| a.0 == name) {
                    asked.push((name, state));
                }
            }
        }
    }
    for c in s.clients.iter_mut() {
        c.task = Task::Stand;
    }
    s.run(2.5, false);
    let same = asked.iter().filter(|a| match s.world.door_named(&a.0) { Some(at) => s.world.door_left(at).state == a.1, None => false }).count();
    // (whether one near by is out of reach is by chance)
    check.line(!asked.is_empty() && same == asked.len(), &format!("{} doors behind a wall or too far away, {} of the wishes for one within 6 m: {} stay as they are", asked.len(), close, same));
    let told: Vec<u32> = s.clients.iter().map(|c| c.session.doors).collect();
    check.line(told.iter().all(|&n| n > 0 && n == told[0]), &format!("everybody hears of every door ({:?})", told));

    // ---- the cupboard
    let inside: Vec<usize> = (0..PLAYERS - 1).filter(|&k| { let p = s.clients[k].place(); s.world.indoors(p[0], p[1], p[2] + 1.0) && s.clients[k].way.len() < 6 && s.clients[k].way.len() > 0 }).collect();
    let lot = loot::cupboard(&mut s, &mut check, &inside);
    if lot.is_some() {
        ground::share(&mut s, &mut check, &inside);
    }

    // the one of the three with the most room to be too fast in, and which way
    let (hurry, yaw, room) = s.clear_run(&[5, 6, 7]);
    s.last = s.now();
    let mut rest = [5, 6, 7].into_iter().filter(|&k| k != hurry);
    let (babble, good) = (rest.next().unwrap(), rest.next().unwrap());

    check.begin();
    // ---- a line that stands still, one that breaks, one that is gone for long, a player who comes in twice, and two cheats: all at once
    let names: Vec<u16> = s.clients.iter().map(|c| c.session.who).collect();
    for k in 0..PLAYERS {
        // (the one that will hurry stays where its way was looked for)
        s.clients[k].task = if k == 0 || k == hurry { Task::Stand } else { Task::Wander };
        s.clients[k].left_heard.clear();
        s.clients[k].came_heard.clear();
        s.clients[k].led.corrected = 0;
        s.clients[k].led.worst = 0.0;
    }
    // held up for 1.5 s
    s.clients[1].held_until = s.now() + 1.5;
    // broken, and back after 3 s
    s.clients[2].task = Task::Stand;
    s.clients[3].task = Task::Stand;
    s.clients[4].task = Task::Stand;
    s.run(1.0, false);
    let stood = [s.clients[2].place(), s.clients[3].place(), s.clients[4].place()];
    s.clients[2].cut();
    s.clients[3].cut();
    // the same key on another line
    let key = s.clients[4].session.player.key.clone();
    s.clients.push(Client::new(&url, "P4", &word, key, stamp));
    let twin = PLAYERS;
    // cheats (the server hangs up on the first after some 5 s of too many messages, so it goes less far than an honest one)
    let hurry_from = s.now();
    s.clients[hurry].cheat_seq = 1_000_000;
    s.clients[hurry].press.yaw = yaw;
    s.clients[hurry].task = Task::Hurry;
    s.clients[babble].task = Task::Babble;
    let mut fastest = 0.0_f64;
    let mut last: [Option<(f64, f64)>; 2] = [None, None];
    let mut back2 = false;
    let end = s.now() + HURRY;
    while s.now() < end {
        s.frame(false);
        if !back2 && s.now() > end - 3.0 {
            back2 = true;
            let me = s.clients[2].session.player.clone();
            s.clients[2].socket = Socket::open(&url).ok();
            s.clients[2].session = Session::new(me, stamp);
        }
        // the cheats' own figures as the server has them
        for (n, &k) in [hurry, babble].iter().enumerate() {
            let p = s.clients[k].way_told;
            let now = s.now();
            if let Some((q, t)) = last[n] {
                if now - t > 1.0 {
                    fastest = fastest.max((p - q) / (now - t));
                    last[n] = Some((p, now));
                }
            } else {
                last[n] = Some((p, now));
            }
        }
    }
    let took = s.now() - hurry_from;
    let went = s.clients[hurry].way_told;
    let may = (took + 0.5) * SPRINT_SPEED as f64;
    check.line(s.clients[hurry].here() && went > 0.5 * room && went > 300.0 && went <= may, &format!("three inputs for every step: {:.0} m in {:.1} s, where an honest one makes {:.0} at most and {:.0} the way it goes", went * 0.03, took, may * 0.03, room * 0.03));
    check.line(fastest <= SPRINT_SPEED as f64 * 1.35, &format!("no cheat goes faster than {:.1} m/s in any second (a sprint is {:.1})", fastest * 0.03, SPRINT_SPEED * 0.03));
    check.line(s.clients[babble].here() && s.clients[babble].led.feet.sound(), "inputs of nonsense move the figure about like any others");
    check.line(s.clients[4].session.stage == Stage::Refused(5) && s.clients[twin].here() && s.clients[twin].session.who == names[4], "the same key on a second line: that one has the figure, and the first is told");
    let q = s.clients[twin].first.unwrap_or([0.0; 3]);
    check.line((q[0] - stood[2][0]).hypot(q[1] - stood[2][1]) < 1.0, "where it stood");
    let q = s.clients[2].place();
    check.line(s.clients[2].here() && s.clients[2].session.who == names[2] && (q[0] - stood[0][0]).hypot(q[1] - stood[0][1]) < 1.0, "back after 3 s with the key: the same figure, where it stood");
    if let Some(l) = lot.filter(|_| inside.contains(&2) && inside.contains(&0)) {
        let (one, other) = (s.clients[0].led.shelves.known(l), s.clients[2].led.shelves.known(l));
        check.line(one.is_some() && one == other, "and it has been told again what is gone from the house");
        let there = ground::lying_of(&s.clients[0]);
        check.line(!there.is_empty() && there == ground::lying_of(&s.clients[2]), "and what lies on the ground");
    }
    check.line(!s.clients[0].left_heard.contains(&names[2]) && !s.clients[0].left_heard.contains(&names[4]), "and nobody was told that they left");
    println!("     the line that stood still for 1.5 s: {} corrections, {:.1} m at most", s.clients[1].led.corrected, s.clients[1].led.worst * 0.03);
    s.until(20.0, |s| s.clients[0].left_heard.contains(&names[3]));
    check.line(s.clients[0].left_heard.contains(&names[3]), "one that does not come back is gone from the island");
    let me = s.clients[3].session.player.clone();
    s.clients[3].socket = Socket::open(&url).ok();
    s.clients[3].session = Session::new(me, stamp);
    s.until(5.0, |s| s.clients[3].here());
    s.run(0.5, false);
    let q = s.clients[3].place();
    check.line(s.clients[3].here() && s.clients[3].session.who == names[3] && s.clients[0].came_heard.contains(&names[3]) && (q[0] - stood[1][0]).hypot(q[1] - stood[1][1]) < 1.0, "it comes back as the same player to the same place");
    let slow = &s.clients[1];
    check.timed(slow.here() && slow.led.corrected <= 12 && !slow.led.slow && slow.led.waiting() < 16, &format!("the one that was held up is back in step ({} inputs unanswered)", slow.led.waiting()));
    let noticed = s.clients[good].led.corrected + s.clients[0].led.corrected;
    check.timed(noticed == 0, "and those with a good line have noticed nothing");
    if noticed > 0 {
        for f in s.clients[good].fixes.iter().chain(s.clients[0].fixes.iter()) {
            println!("     {}", f);
        }
    }
    // ---- for netwalk back
    s.clients[0].task = Task::Stand;
    s.run(1.0, false);
    let c = &s.clients[0];
    let p = c.place();
    let mut kept = format!("{} {} {} {} {}\n", c.session.who, c.session.player.key.iter().map(|b| format!("{:02x}", b)).collect::<String>(), p[0], p[1], p[2]);
    // (its bag; and the house: its seed and its marks)
    kept.push_str(&format!("{}\n", bag_of(c)));
    kept.push_str(&format!("{}\n", lot.map_or(String::new(), |l| house_of(c, l))));
    kept.push_str(&format!("{}\n", ground::lying_of(c)));
    for d in s.world.doors.list.iter() {
        kept.push_str(&format!("{} {} {} {}\n", d.lot_x.to_bits(), d.lot_y.to_bits(), d.n, d.open as u8));
    }
    std::fs::write(&args[3], kept).unwrap();
    check.end();
}
