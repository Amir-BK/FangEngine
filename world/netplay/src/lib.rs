// netplay - a client's side of the multiplayer server (docs/design/multiplayer.md): what it says and what it makes of what it hears. It has no socket:
// whole messages go in (Session::hear) and come out (Session::post); line.rs carries them, and world/netwalk with a delay of its own making.
// The player's own figure is worldlib's Led, which the game has, since it is drawn and followed there; the others are in here (Company).

pub mod clock;
pub mod line;
pub mod probe;

use survival::bag::{Cell, Entry};
use survival::item;
use wire_rs::ask::{self, Ask};
use wire_rs::near;
use wire_rs::tell::{self, Piece, Tell};
use worldlib::character::Character;
use worldlib::company::Company;
use worldlib::doorways::{DoorLeft, DoorName};
use worldlib::felled::Thing;
use worldlib::fleet;
use worldlib::flock::{Flock, ToldBeast};
use worldlib::led::{Led, Wish};
use worldlib::throng::{Throng, Told};
use worldlib::walker::{Feet, Press, Seen};
use worldlib::world::World;

pub const PROTOCOL: u16 = 17;

// Who wants to play: `key` is what the server gave this player at the first time, or nothing.
#[derive(Clone)]
pub struct Player {
    pub name: String,
    pub word: String,
    pub key: Vec<u8>,
    pub looks: Vec<u8>, // what it wears: people.rs's Outfit::to_bytes
}

// Something that is heard once (Tell::Heard): a bell, somebody who comes off a bicycle, a car that hits something.
pub const BELL: u8 = 1;
pub const FALL: u8 = 2;
pub const CRASH: u8 = 3;
pub const THUD: u8 = 5; // a car hits a zombie
// Not the server's: this game's own word for something that breaks near (worldlib's splinters.rs); `loud` says of what stuff it is.
pub const CRACK: u8 = 254;
const HEARD_MOST: usize = 16; // that wait to be taken

#[derive(Clone, Copy, PartialEq)]
pub struct Heard {
    pub what: u8,
    pub loud: u8, // metres a second
    pub at: [f64; 3],
}

#[derive(Clone, Copy, PartialEq)]
pub enum Stage {
    Away,         // no line, or nothing said yet
    Greeted,      // hello has been said
    Welcome,      // let in: the server looks for a spot to stand on
    Here,         // on the island
    Refused(u8),  // told no, and why
}

pub struct Session {
    pub stage: Stage,
    pub player: Player,
    pub new_key: bool, // the server has given a key: to be kept, or the figure is lost with this session
    pub who: u16,
    pub company: Company,
    pub throng: Throng, // the zombies
    pub flock: Flock,   // the animals
    pub notices: Vec<String>, // what the server's keeper said, or what has become of the player, for the screen to take
    pub silent: f32, // seconds since the server was last heard
    pub reports: u32,
    pub doors: u32, // news of doors
    pub caught: u32, // times that a zombie has caught the player
    pub heard: Vec<Heard>, // what is heard once, for the sounds to take
    stamp: u32,
    out: Vec<Vec<u8>>,
}

// Why the server says no, for the player to read.
pub fn reason(why: u8) -> &'static str {
    match why {
        1 => "This game and the server are of different versions.",
        2 => "That is not the server's password.",
        3 => "The server does not take this name.",
        4 => "The server is full.",
        5 => "You have joined from somewhere else.",
        6 => "You were sent off the server.",
        _ => "The server said no.",
    }
}

// Why the figure is somewhere else, for the player to read.
pub fn moved(why: u8) -> &'static str {
    match why {
        1 => "A zombie got hold of you. You wake up somewhere else, with everything you had",
        2 => "The aircraft came down hard. You wake up somewhere else, with everything you had",
        3 => "You fell too hard. You wake up somewhere else, with everything you had",
        4 => "An animal brought you down. You wake up somewhere else, with everything you had",
        _ => "You are somewhere else now",
    }
}

impl Session {
    // `stamp` is walker::sign of the world here: with another one than the server's one would walk through its walls, or see a can where an apple is.
    pub fn new(player: Player, stamp: u32) -> Session {
        Session { stage: Stage::Away, player: player, new_key: false, who: 0, company: Company::new(), throng: Throng::new(), flock: Flock::new(), notices: Vec::new(), silent: 0.0, reports: 0, doors: 0, caught: 0, heard: Vec::new(), stamp: stamp, out: Vec::new() }
    }

    // A line is open.
    pub fn greet(&mut self) {
        let p = &self.player;
        self.out.clear();
        self.out.push(ask::write(&Ask::Hello { protocol: PROTOCOL, world: self.stamp, key: p.key.clone(), name: p.name.as_bytes().to_vec(), word: p.word.trim().as_bytes().to_vec(), looks: p.looks.clone() }));
        self.stage = Stage::Greeted;
        self.silent = 0.0;
    }

    // What the player wears now; the others hear of it when it is something else.
    pub fn wear(&mut self, looks: &[u8]) {
        if self.player.looks.as_slice() == looks {
            return;
        }
        self.player.looks = looks.to_vec();
        if self.stage == Stage::Welcome || self.stage == Stage::Here {
            self.out.push(ask::write(&Ask::Looks { looks: looks.to_vec() }));
        }
    }

    // The line is gone. The figure stands where it is, and the others are out of sight.
    pub fn lost(&mut self, led: &mut Led) {
        if let Stage::Refused(_) = self.stage {
            return;
        }
        self.stage = Stage::Away;
        self.company = Company::new();
        self.throng = Throng::new();
        self.flock = Flock::new();
        self.out.clear();
        led.restart();
    }

    // A message has come. False: it is none that one understands, and the line is no use.
    pub fn hear(&mut self, message: &[u8], led: &mut Led, world: &mut World, body: &mut Character) -> bool {
        let t = match tell::read(message) {
            Some(t) => t,
            None => return false,
        };
        self.silent = 0.0;
        match t {
            Tell::Welcome { who, key, .. } => {
                self.who = who;
                if key.len() > 0 {
                    self.player.key = key;
                    self.new_key = true;
                }
                self.company = Company::new();
                self.throng = Throng::new();
                self.flock = Flock::new();
                world.reset_doors(); // (the server says which are not as they were made)
                // (and it has cars and bicycles that are solid, and says which of them somebody has touched. Only after the stamp)
                world.reset_fleet();
                world.reset_felled();
                world.set_fleet(true);
                self.stage = Stage::Welcome;
                led.restart();
            }
            Tell::No { why } => self.stage = Stage::Refused(why),
            Tell::Came { who, name, looks } => self.company.came(who, String::from_utf8_lossy(&name).into_owned(), looks),
            Tell::Notice { text } => self.notices.push(String::from_utf8_lossy(&text).into_owned()),
            Tell::Here { .. } | Tell::Kept { .. } => {} // (nobody asked)
            Tell::Left { who } => self.company.left(who),
            Tell::Door { lot_x, lot_y, n, state, points, mends } => {
                world.leave_door(&DoorName { lot_x: lot_x, lot_y: lot_y, n: n }, &DoorLeft { state: state, points: points, mends: mends });
                self.doors += 1;
                led.rewalk(world, body);
            }
            Tell::House { lot_x, lot_y, seed, marks } => {
                let marks: Vec<(u64, u16)> = marks.iter().map(|m| (m.id, m.count)).collect();
                led.shelves.told(lot_x, lot_y, seed, &marks);
            }
            Tell::Mark { lot_x, lot_y, id, count } => led.shelves.mark(lot_x, lot_y, id, count),
            Tell::Lies { id, item, count, x, y, z } => led.shelves.lies(id, item, count, [x, y, z]),
            Tell::Bag { pieces } => {
                led.bag.list = listed(&pieces);
                led.told = true;
            }
            Tell::Cargo { id, there, pieces } => led.hears_cargo(id, there == 1, listed(&pieces)),
            Tell::Herd { step, area_x, area_y, list } => {
                let them: Vec<Told> = list.iter().map(|z| Told { id: z.id, at: [near::whole(z.x, area_x), near::whole(z.y, area_y), near::whole_up(z.z)], turn: z.turn, kind: z.kind, state: z.state }).collect();
                self.throng.told(step, &them);
            }
            Tell::Fauna { step, area_x, area_y, list } => {
                let them: Vec<ToldBeast> = list.iter().map(|b| ToldBeast { id: b.id, at: [near::whole(b.x, area_x), near::whole(b.y, area_y), near::whole_up(b.z)], turn: b.turn, kind: b.kind, state: b.state, flags: b.flags }).collect();
                self.flock.told(step, &them);
            }
            Tell::Moved { why } => {
                // (it stands still until the next report, which has it in another place)
                led.taken();
                self.caught += (why == 1) as u32;
                self.notices.push(moved(why).to_string());
            }
            // How a record of a car or bicycle is now: what is solid here is as the server has it.
            Tell::Stands { id, kind, area_x, area_y, n, how, x, y, angle, style, look, paint, z, pitch, roll, seats } => {
                let home = fleet::Home { kind: kind, cx: area_x as i32 - 32768, cy: area_y as i32 - 32768, n: n };
                let stand = fleet::Stand { home: home, how: how, x: x, y: y, angle: angle, style: style, look: look, paint: paint, z: z, pitch: pitch, roll: roll };
                // (one that the world does not take is no vehicle)
                if world.fleet_put(id, &stand) {
                    led.convoy.stands(id, &stand, &seats);
                }
                led.rewalk(world, body);
            }
            Tell::Rolls { step, list } => {
                for r in list.iter() {
                    led.convoy.rolls(step, r.id, &fleet::Rolled { x: r.x, y: r.y, z: r.z, yaw: r.angle, pitch: r.pitch, roll: r.roll, wheel: r.steer, speed: r.speed });
                }
            }
            Tell::Seated { turn, id, place } => led.seated(turn, id, place),
            // (bits that are no state, or a kind of vehicle that this game does not know, are let be)
            Tell::Ride { answered, id, kind, bits, .. } => {
                let _ = led.driven(world, body, answered, id, kind, &bits);
            }
            Tell::Heard { what, loud, x, y, z } => {
                if self.heard.len() < HEARD_MOST {
                    self.heard.push(Heard { what: what, loud: loud, at: Seen { x: x, y: y, z: z, yaw: 0, speed: 0, aside: 0, state: 0 }.place() });
                }
            }
            // A fence or the like lies from now on, or stands again: out of what is solid here in the same step as there, as a door.
            Tell::Broke { how, kind, x, y } => {
                led.broke(world, body, how, &Thing { kind: kind, x: x, y: y });
            }
            Tell::Now { step, answered, waiting, own, others } => {
                if self.stage != Stage::Welcome && self.stage != Stage::Here {
                    return false;
                }
                self.stage = Stage::Here;
                self.reports += 1;
                let feet = Feet { x: own.x, y: own.y, z: own.z, road: own.road, depth: own.depth, yaw: own.yaw, speed: own.speed, aside: own.aside, legs: own.legs, state: own.state };
                if !feet.sound() {
                    return false;
                }
                led.answer(world, body, answered, &feet);
                led.queued(waiting);
                self.company.report(step);
                for o in others.iter() {
                    self.company.seen(step, o.who, Seen { x: o.x, y: o.y, z: o.z, yaw: o.yaw, speed: o.speed, aside: o.aside, state: o.state });
                }
            }
        }
        true
    }

    // Time goes by. (The own figure's goes by in Led::advance, before this.)
    pub fn advance(&mut self, led: &mut Led, dt: f32) {
        self.silent += dt;
        self.company.advance(dt);
        if let Some(at) = self.company.now() {
            self.throng.advance(at);
            self.flock.advance(at, dt);
        }
        led.convoy.advance(self.company.now());
        led.server_time = self.company.now().map(|step| step * worldlib::walker::STEP as f64);
        for why in led.said.drain(..) {
            self.notices.push(why.to_string());
        }
        for (seq, press, turn) in led.out.drain(..) {
            self.out.push(ask::write(&Ask::Step { seq: seq, ahead: press.ahead, aside: press.aside, held: press.held, yaw: press.yaw, pitch: press.pitch, turn: turn }));
        }
        for w in led.wishes.drain(..) {
            self.out.push(ask::write(&match w {
                Wish::Door { name, open } => Ask::Door { lot_x: name.lot_x, lot_y: name.lot_y, n: name.n, opens: open as u8 },
                Wish::Take { lot_x, lot_y, id, want } => Ask::Take { lot_x: lot_x, lot_y: lot_y, id: id, want: want },
                Wish::Move { id, from, to, turned, n } => Ask::Move { id: id, from_place: from.place, from_x: from.x, from_y: from.y, to_place: to.place, to_x: to.x, to_y: to.y, turned: turned as u8, count: n },
                Wish::Drop { from } => Ask::Drop { place: from.place, x: from.x, y: from.y },
                Wish::Pick { id, to } => {
                    let (cell, turned) = to.unwrap_or((Cell::new(ANYWHERE, 0, 0), false));
                    Ask::Pick { id: id, place: cell.place, x: cell.x, y: cell.y, turned: turned as u8 }
                }
                Wish::Open { id } => Ask::Open { id: id },
                Wish::Board { id, home, place } => Ask::Board { kind: home.kind, area_x: (home.cx + 32768) as u16, area_y: (home.cy + 32768) as u16, n: home.n, id: id, place: place },
                Wish::Leave => Ask::Leave,
                Wish::Dress { id } => Ask::Dress { id: id },
            }));
        }
        for (lot_x, lot_y) in led.shelves.ask.drain(..) {
            self.out.push(ask::write(&Ask::House { lot_x: lot_x, lot_y: lot_y }));
        }
    }

    // The messages to be sent now, oldest first.
    pub fn post(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.out)
    }
}

const ANYWHERE: u8 = 255; // Ask::Pick's place for "wherever there is room"

// A list as the server says it. (What no game knows is left out, so that nothing here has to ask.)
fn listed(pieces: &[Piece]) -> Vec<Entry> {
    pieces.iter().filter(|p| (p.item as usize) < item::COUNT).map(|p| Entry { item: p.item, count: p.count, place: p.place, x: p.x, y: p.y, turned: p.turned == 1 }).collect()
}

// An input that asks for nothing, looking the way of `yaw` and `pitch`.
pub fn still(yaw: u16, pitch: u16) -> Press {
    Press { ahead: 128, aside: 128, held: 0, yaw: yaw, pitch: pitch }
}
