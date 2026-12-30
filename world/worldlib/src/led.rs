// led - the player's own figure when a server decides where it is (docs/design/multiplayer.md). It goes at once, by the server's own step
// (walker.rs): every thirtieth of a second one input is taken, walked here and handed out to be sent. The inputs that the server has not
// answered are kept with where each ended. An answer says where the figure was after one of them; if that is not where it was here, the
// figure starts from the server's place and walks the rest again, and what is seen of the difference is eased away.
//
// At the wheel of a car or in the saddle of a bicycle it goes ahead in the same way, by the vehicle's step (fleet.rs; docs/design/vehicles.md,
// "Piece one: going ahead"). The server's word for that is the ride behind each answer, held bit for bit against what was here. An input
// is pressed in a turn (the server's count of one's getting in and out): one of another turn than one's own, or of the ones after a fall,
// is a step with nothing pressed, here as there. Who sits beside the driver moves nothing.
//
// At the stick of an aircraft it is as at the wheel. Out of the door (docs/design/vehicles.md, "Aircraft, jumps and parachutes") the server
// says so, with no guess before, and behind each answer how one falls: each input from there on is one step in the air (fleetair::dive),
// held against the server's in the same way. Down one is by the same input on both sides (fleetair::lands), and walks from the next one on;
// where one side has it sooner, the server's word decides.

use fang::math::exp2;
use survival::bag::{self, Bag, Cell, Entry};

use crate::angles::wrap64;
use crate::bikes::BikeState;
use crate::chunk::WATER_Y;
use crate::character::{wrap_angle, Character};
use crate::convoy::{Convoy, Rolling};
use crate::doorways::DoorName;
use crate::felled::Thing;
use crate::cardrive::CarState;
use crate::fleet::{self, Home, Ride, Way, CAR};
use crate::fleetair::{self, air_of, DIVER};
use crate::obstacle::Obstacle;
use crate::ride::{self, BikeRide, BoatRide, CarRide, DiveRide, Flown, ASSIST, BRAKE, FLAPS};
use crate::shared::Nearby;
use crate::shelves::{Shelves, Target};
use crate::skydive::{self, Landed};
use crate::splinters::Splinters;
use crate::standin::Blows;
use crate::walker::{self, Feet, Press, STEP};
use crate::world::World;

const KEPT_MOST: usize = 60; // inputs without an answer (2 s): with more the figure stands and waits
const BEHIND_MOST: f32 = 5.0; // steps made up after a slow frame; what is more is let go
const EASE: f32 = 15.0; // halvings a second of a difference: a tenth is left after a fifth of a second
const QUEUE_SEEN: u32 = 15; // answers (a second): if inputs waited at the server in every one of them, the line has none left to give, and
const SLOWER: f32 = 0.95; // the clock here goes slower until they are used up. (It may also just be a fast clock.)
const JUMP: f64 = 200.0; // game units (6 m): a difference larger than this is not eased but shown
const TAPS: u16 = FLAPS | ASSIST | BRAKE; // at the stick: keys that may be down for less than a step and have to be seen all the same

// Tell::Seated on foot (`id` 0): how one came to be there, where that is the air.
pub const JUMPED: u8 = 3;
pub const LANDED: u8 = 4;

// Where an input has left what it moved.
#[derive(Clone, Copy)]
enum After {
    Foot(Feet),
    Wheel(Ride),
    Air(DiveRide),
    Still, // it moved nothing: a seat beside the driver, or no vehicle to move (yet, or the rider is off it)
}

// Out of the door, until the server says that one is down.
#[derive(Clone, Copy)]
enum Aloft {
    No,
    Waits,           // one has jumped, and no word yet of how one falls: an input moves nothing
    Falls(DiveRide), // after the last input taken
    Down,            // down here: one walks, and the server has not said so yet
}

// An input that the server has not answered: what was pressed, and the turn it was pressed in. What of it counts is worked out anew each
// time it is taken.
#[derive(Clone, Copy)]
struct Kept {
    seq: u32,
    press: Press,
    turn: u8,
    after: After,
}

// What a player wants done, which only the server does.
#[derive(Clone, Copy, PartialEq)]
pub enum Wish {
    Door { name: DoorName, open: bool },
    Take { lot_x: u64, lot_y: u64, id: u64, want: u8 }, // a thing of a house, or a front of one (shelves.rs, FRONT_ID): 1 opens it, 0 shuts it
    // `n` of what is in a cell go to another one. A cell of place bag::ON_LINE is one of the garment `id` that lies on the ground (else 0).
    Move { id: u32, from: Cell, to: Cell, turned: bool, n: u16 },
    Drop { from: Cell }, // what is in a cell of one's own, to lie on the ground with all that is in it
    Pick { id: u32, to: Option<(Cell, bool)> }, // a thing on the ground: into that cell (turned or not), or wherever there is room
    Open { id: u32 }, // what is in this garment on the ground is to be told as well (of bag::SHOWN at most); 0: of none any more
    // Into a car or onto a bicycle, or over to another place of the one that one sits in: a record by its number, or (`id` 0) the seed's
    // own by its home. `place` 255: the first that is free.
    Board { id: u32, home: Home, place: u8 },
    Leave, // out of it
    Dress { id: u32 }, // field-dress a dead animal carcass
}

// What is in a garment that one looks into where it lies, as the server says: first the garment, in the hands, then its things, each in
// its cell of the grid INSIDE + HANDS. (bag::ON_LINE names those cells in a Wish.)
#[derive(Clone)]
pub struct Cargo {
    pub id: u32,
    pub list: Vec<Entry>,
}

// Where to draw the figure.
#[derive(Clone, Copy)]
pub struct Shown {
    pub at: [f64; 3],
    pub yaw: f32,
    pub speed: f32,
    pub aside: f32,
    pub legs: f32,
    pub state: u16,
}

pub struct Led {
    pub stamp: u32,   // of the world here (walker::stamp), for the hello
    pub placed: bool, // the server has said where the figure is
    pub feet: Feet,   // after the last input taken
    before: Feet,     // one step earlier: the picture is between the two
    since: f32,       // seconds since that step
    seq: u32,         // of the last input taken
    settled: (u32, Feet), // the last answer
    kept: Vec<Kept>,
    pub out: Vec<(u32, Press, u8)>, // to be sent, oldest first, each with the turn it was pressed in; whoever sends them empties it
    off: [f64; 3], // what is left to ease away
    pub corrected: u32, // answers that were not what was walked or driven here,
    pub worst: f64,     // and the largest difference so far, game units
    pub walked: u32,    // answers on foot held against what was walked here,
    pub checked: u32,   // rides of the server's held against what was driven here,
    pub off_wheel: u32, // and those of them that were others (they are in `corrected` too)
    pub turn: u8,       // the server's last word (Tell::Seated)
    pub server_time: Option<f64>, // seconds since the server began, as its word has them: the clock of the weather (skies.rs)
    pub askew: u8,      // added to the turn of the inputs taken from now on: 0, but for a check that sends some of another turn
    pub ride: Option<Ride>,    // at the wheel: the vehicle after the last input taken (None: the server has not said how it is)
    ride_before: Option<Ride>, // one step earlier
    base: Option<(u32, Ride)>,  // the server's ride, after that input
    at_wheel: (u32, Option<Ride>), // the input answered last at the wheel, and the ride after it here
    fell: Option<u32>,  // the input that the rider came off with
    falls: bool,        // the server has said that it came off: the next answer names the input
    off_turn: f64,      // what is left to ease away of the vehicle's heading
    aloft: Aloft,
    dive_before: Option<DiveRide>, // one step earlier
    air_base: Option<(u32, DiveRide)>,  // the server's fall, after that input
    at_air: (u32, Option<DiveRide>),    // the input answered last in the air, and how one fell after it here
    down_at: Option<u32>,               // the input that one came down with here
    short: Option<DiveRide>,            // the server has one down and it is not so here: how one fell
    amiss: bool,                        // ... and the next answer is not held against what was here: it is taken
    told_down: Option<Landed>,          // the landing that the picture has been told of
    pub landed: Option<Landed>,         // one has come down: for the picture (whoever shows it takes it)
    pub off_air: u32,                   // falls of the server's that were not as here (they are in `corrected` too)
    taps: u16,  // at the stick: what has been tapped since the last input,
    notches: i32, // and how far the wheel has been turned
    pub took: bool,  // the stick was taken with R, which is still down (shared.rs)
    pub up: bool,    // as a passenger one is in the air, as far as the others see it (shared.rs)
    pub pulls: bool, // the parachute has been asked for (flightkeys.rs)
    pub bump: f64,      // the speed that one's own vehicle has run into something at, since this was last put back
    pub came_off: bool, // the server has said that one came off a bicycle (whoever shows it puts this back)
    pub said: Vec<&'static str>, // why something that was asked for is not asked of the server: to be shown
    pub jumped: bool, // it is somewhere else all at once: the camera goes with it (whoever sees to that puts this back)
    pub sneaks: bool, // the key that turns sneaking on and off
    pub slow: bool, // the clock goes slower now
    pub rate: f32, // what a second of the game's frames counts for here: near 1, so that the steps keep to the server's clock (netplay's clock.rs)
    pub door: Option<(DoorName, bool)>, // the door in front, and whether it stands open (shared.rs)
    pub target: Option<Target>, // what else E would do: a thing of a house, or a front
    pub wishes: Vec<Wish>, // for the server to do; whoever sends them empties it
    pub shelves: Shelves, // what lies in the houses, as the server says
    pub bag: Bag, // and what the player wears and carries, as the server says (the keys of `hot` are the client's: invshared.rs)
    pub told: bool, // it has said so since the line is open
    pub looking: Vec<u32>, // the garments on the ground that one has asked to look into,
    pub cargo: Vec<Cargo>, // what the server says is in those that it has told of,
    pub refused: Vec<u32>, // those that it has said it will not tell of, until invshared has seen to them,
    pub clicked: u32,      // and one that the window wants a section of (invshared.rs; 0: none)
    pub bag_open: bool, // its window is: E does nothing then
    pub strikes: bool, // the player wants a blow with the fists: it comes in the next step if it may (standin.rs)
    pub blows: Blows, // those there have been
    pub convoy: Convoy, // what one sits in, and the vehicles that roll
    pub splinters: Splinters, // what is seen of what cars go through
    broke: Vec<Obstacle>, // that one's own has, in the input just taken
    pub(crate) pressed: bool,   // E was down in the last frame,
    pub(crate) pressed_r: bool, // and R
    pub(crate) nearby: Option<Nearby>, // the vehicle that F would take (shared.rs)
    pub(crate) aboard: bool,           // one sat in one in the last frame,
    pub(crate) seen: Option<Rolling>,  // and its car was drawn so
    queue: u32,     // answers in a row that found inputs waiting
    near: Vec<Obstacle>,
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn turned(a: f64, b: f64, t: f64) -> f64 {
    a + wrap64(b - a) * t
}

// x, y, height and heading of a ride.
fn pose(ride: &Ride) -> [f64; 4] {
    let f = f64::from_bits;
    match ride {
        Ride::Car(r) => [f(r.x), f(r.y), f(r.z), f(r.angle)],
        Ride::Bike(r) => [f(r.at[0]), f(r.at[1]), f(r.at[2]), f(r.angle)],
        Ride::Boat(r) => [f(r.x), f(r.y), WATER_Y, f(r.angle)],
        Ride::Air(r) => {
            let a = air_of(r);
            [a.at[0], a.at[1], a.at[2], a.angle]
        }
    }
}

fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]) + (a[2] - b[2]) * (a[2] - b[2])).sqrt()
}

impl Led {
    pub fn new() -> Led {
        let n = Feet::nowhere();
        let mut shelves = Shelves::new(0);
        shelves.shared = true;
        Led { stamp: 0, placed: false, feet: n, before: n, since: 0.0, seq: 0, settled: (0, n), kept: Vec::new(), out: Vec::new(), off: [0.0; 3], corrected: 0, worst: 0.0, walked: 0, checked: 0, off_wheel: 0, turn: 0, server_time: None, askew: 0, ride: None, ride_before: None, base: None, at_wheel: (0, None), fell: None, falls: false, off_turn: 0.0, aloft: Aloft::No, dive_before: None, air_base: None, at_air: (0, None), down_at: None, short: None, amiss: false, told_down: None, landed: None, off_air: 0, taps: 0, notches: 0, took: false, up: false, pulls: false, bump: 0.0, came_off: false, said: Vec::new(), jumped: false, sneaks: false, slow: false, rate: 1.0, door: None, target: None, wishes: Vec::new(), shelves: shelves, bag: Bag::empty(), told: false, looking: Vec::new(), cargo: Vec::new(), refused: Vec::new(), clicked: 0, bag_open: false, strikes: false, blows: Blows::new(), convoy: Convoy::new(), splinters: Splinters::new(), broke: Vec::new(), pressed: false, pressed_r: false, nearby: None, aboard: false, seen: None, queue: 0, near: Vec::new() }
    }

    // The line is a new one: the server numbers from the start, and will say where the figure is.
    pub fn restart(&mut self) {
        self.placed = false;
        self.seq = 0;
        self.kept.clear();
        self.out.clear();
        self.wishes.clear();
        self.door = None;
        self.target = None;
        self.shelves.forget_all();
        // (the keys are one's own, not the server's: they stay)
        let hot = self.bag.hot;
        self.bag = Bag::empty();
        self.bag.hot = hot;
        self.told = false;
        self.looking.clear();
        self.cargo.clear();
        self.refused.clear();
        self.clicked = 0;
        self.convoy.forget();
        self.splinters.forget();
        self.slow = false;
        self.queue = 0;
        self.turn = 0;
        self.fell = None;
        self.falls = false;
        self.came_off = false;
        self.said.clear();
        self.nearby = None;
        self.leave_wheel();
        self.leave_air();
    }

    // Nothing is driven any more, or not yet.
    fn leave_wheel(&mut self) {
        self.ride = None;
        self.ride_before = None;
        self.base = None;
        self.at_wheel = (0, None);
        self.off = [0.0; 3];
        self.off_turn = 0.0;
        self.bump = 0.0;
        self.seen = None;
        self.taps = 0;
        self.notches = 0;
        self.up = false;
    }

    // Nobody is in the air any more.
    fn leave_air(&mut self) {
        self.aloft = Aloft::No;
        self.dive_before = None;
        self.air_base = None;
        self.at_air = (0, None);
        self.down_at = None;
        self.short = None;
        self.amiss = false;
        self.told_down = None;
        self.landed = None;
        self.pulls = false;
    }

    // The server's word about seats: from now on this is one's turn, in that place of that vehicle, or (`id` 0) on foot, where the next
    // answer has the figure. `place` then says how it came to be there: 0 got out, 1 fell and is down, 2 taken out, 3 jumped and in the
    // air, 4 down again (the turn is as it was, and what is pressed goes on as walking).
    pub fn seated(&mut self, turn: u8, id: u32, place: u8) {
        self.turn = turn;
        self.convoy.seated(id, place);
        if id == 0 && place == LANDED {
            match self.aloft {
                Aloft::Falls(d) => self.short = Some(d),
                Aloft::Waits => {}
                // (down here too: the next answer is held against what was walked, as any)
                _ => {
                    self.aloft = Aloft::No;
                    return;
                }
            }
            self.aloft = Aloft::No;
            self.air_base = None;
            self.amiss = true;
            return;
        }
        self.leave_wheel();
        self.leave_air();
        self.nearby = None;
        if id == 0 {
            self.placed = false;
            self.falls = place == 1;
            self.came_off = self.came_off || place == 1;
            if place == JUMPED {
                self.aloft = Aloft::Waits;
            }
        } else {
            // (whoever has got into something is up again)
            self.fell = None;
            self.falls = false;
        }
    }

    // The server has taken the figure away and will say where it is now. What it has not answered yet it may still take, there.
    pub fn taken(&mut self) {
        self.placed = false;
        self.strikes = false;
        self.wishes.clear();
        self.door = None;
        self.target = None;
        self.looking.clear();
        self.cargo.clear();
        self.refused.clear();
        self.clicked = 0;
        // (whoever sat somewhere has been told that it is out of it before this)
        self.convoy.mine = None;
        self.leave_wheel();
        self.leave_air();
    }

    // ---- what one is in the air

    // Out of the door and not down: the picture is a fall's.
    pub fn in_air(&self) -> bool {
        matches!(self.aloft, Aloft::Waits | Aloft::Falls(_))
    }

    // How one falls, after the last input taken.
    pub fn falling(&self) -> Option<DiveRide> {
        match self.aloft {
            Aloft::Falls(d) => Some(d),
            _ => None,
        }
    }

    // One's own fall as it is to be drawn: after the last two inputs, how far the picture is from the one to the other, and what is left of
    // a correction (game units).
    pub fn fall_shown(&self) -> Option<(DiveRide, DiveRide, f64, [f64; 3])> {
        let now = self.falling()?;
        Some((self.dive_before.unwrap_or(now), now, (self.since / STEP).max(0.0).min(1.0) as f64, self.off))
    }

    // And one's own aircraft at the stick, the heading last in what is left.
    pub fn stick_shown(&self) -> Option<(Flown, Flown, f64, [f64; 4])> {
        let now = match self.ride {
            Some(Ride::Air(r)) => r,
            _ => return None,
        };
        let before = match self.ride_before {
            Some(Ride::Air(r)) => r,
            _ => now,
        };
        Some((before, now, (self.since / STEP).max(0.0).min(1.0) as f64, [self.off[0], self.off[1], self.off[2], self.off_turn]))
    }

    // The chunks that have to be there by the time what one is in comes (a world for many asks an eye for each).
    pub fn ahead(&self) -> Vec<[i32; 2]> {
        match (self.ride, self.falling()) {
            (Some(r), _) => fleet::chunks_soon(&r),
            (None, Some(d)) => fleetair::dive_soon(&d),
            (None, None) => Vec::new(),
        }
    }

    // Where the figure is seen, on foot or in the air.
    fn figure_at(&self) -> [f64; 3] {
        match self.fall_shown() {
            Some((a, b, t, off)) => {
                let f = f64::from_bits;
                [mix(f(a.at[0]), f(b.at[0]), t) + off[0], mix(f(a.at[1]), f(b.at[1]), t) + off[1], mix(f(a.at[2]), f(b.at[2]), t) + off[2]]
            }
            None => self.shown().at,
        }
    }

    // The picture is told of a landing once, however often the steps to it are taken.
    fn come_down(&mut self, l: Landed) {
        if self.told_down != Some(l) {
            self.told_down = Some(l);
            self.landed = Some(l);
        }
    }

    // ---- what one asks to have done with one's things (the server does it, and tells what is so then)

    // What is in one cell of one's own goes to another: a move, a stack onto its like, onto the body (worn) or into the hands (held).
    // (What is done with a garment that lies on the ground is asked for by invshared.rs.)
    pub fn drag(&mut self, from: Cell, to: Cell, turned: bool, n: u16) {
        self.wishes.push(Wish::Move { id: 0, from: from, to: to, turned: turned, n: n });
    }

    // Looks into the garment `id` that lies on the ground as well, while there are fewer than bag::SHOWN; 0: into none any more.
    pub fn look_into(&mut self, id: u32) {
        if id == 0 {
            if !self.looking.is_empty() {
                self.wishes.push(Wish::Open { id: 0 });
            }
            self.looking.clear();
            self.cargo.clear();
        } else if self.looking.len() < bag::SHOWN && !self.looking.contains(&id) {
            self.looking.push(id);
            self.wishes.push(Wish::Open { id: id });
        }
    }

    // Looks into `id` in the place of `other`, with all places taken: the line has no word for "no more of that one", so all are ended and
    // the rest asked for again. What has been told of them stays.
    pub fn look_instead(&mut self, id: u32, other: u32) {
        self.looking.retain(|&i| i != other);
        self.cargo.retain(|c| c.id != other);
        self.looking.push(id);
        self.wishes.push(Wish::Open { id: 0 });
        for &i in self.looking.iter() {
            self.wishes.push(Wish::Open { id: i });
        }
    }

    // The server tells what is in a garment, or (`there` false) that it will not: it is gone, or out of reach. (An answer about one that
    // one has turned from since is let be.)
    pub fn hears_cargo(&mut self, id: u32, there: bool, list: Vec<Entry>) {
        if !self.looking.contains(&id) {
            return;
        }
        self.cargo.retain(|c| c.id != id);
        if there {
            self.cargo.push(Cargo { id: id, list: list });
        } else {
            self.looking.retain(|&i| i != id);
            self.refused.push(id);
        }
    }

    // What is in a garment that one looks into, the garment first; None: not told.
    pub fn cargo_of(&self, id: u32) -> Option<&[Entry]> {
        self.cargo.iter().find(|c| c.id == id).map(|c| &c.list[..])
    }

    // How many inputs waited at the server when it last answered.
    pub fn queued(&mut self, waiting: u8) {
        if waiting == 0 {
            self.queue = 0;
            self.slow = false;
        } else {
            self.queue += 1;
            self.slow = self.slow || self.queue >= QUEUE_SEEN;
        }
    }

    // Inputs that the server has not answered yet.
    pub fn waiting(&self) -> usize {
        self.kept.len()
    }

    // The number of the last input taken.
    pub fn seq(&self) -> u32 {
        self.seq
    }

    // The input that the rider came off with, if it has since it last got into something.
    pub fn fell(&self) -> Option<u32> {
        self.fell
    }

    // Is that input one of those that a fall takes?
    fn is_down(&self, seq: u32) -> bool {
        self.fell.map_or(false, |f| seq > f && seq - f <= fleet::DOWN as u32)
    }

    fn step(&mut self, world: &mut World, body: &mut Character, press: &Press) {
        let c = self.feet.chunk();
        world.settle(c[0], c[1], walker::NEAR);
        self.before = self.feet;
        walker::walk(world, body, &mut self.feet, press, &mut self.near);
    }

    // One step at the wheel with what counts of input `seq`; and the speed it ran into something at.
    fn drive(&mut self, world: &mut World, seq: u32, press: &Press) -> (After, f64) {
        self.ride_before = self.ride;
        if self.fell.map_or(false, |f| seq > f) {
            return (After::Still, 0.0);
        }
        let mut ride = match self.ride {
            Some(r) => r,
            None => return (After::Still, 0.0),
        };
        let c = ride.chunk();
        world.settle(c[0], c[1], walker::NEAR);
        let mut way = Way::new(self.convoy.mine.and_then(|m| world.fleet_own(m.id)));
        let went = fleet::step_on(world, &mut ride, Some(press), &mut way, &mut self.near);
        // (whoever is in an aircraft that crashes is carried off, and is not down as who comes off a bicycle is)
        if went.fell && !matches!(ride, Ride::Air(_)) {
            self.fell = Some(seq);
        }
        self.broke = way.broke;
        self.ride = Some(ride);
        (After::Wheel(ride), went.bump)
    }

    // One step in the air with what counts of input `seq`; the one that comes down puts the figure on its feet.
    fn drop_step(&mut self, world: &mut World, mut d: DiveRide, seq: u32, press: &Press) -> After {
        let c = d.chunk();
        world.settle(c[0], c[1], walker::NEAR);
        self.dive_before = Some(d);
        self.before = self.feet;
        match fleetair::dive(world, &mut d, press) {
            None => {
                self.aloft = Aloft::Falls(d);
                self.feet = fleetair::feet_of(&d);
                After::Air(d)
            }
            Some(l) => {
                self.aloft = Aloft::Down;
                self.down_at = Some(seq);
                self.feet = fleetair::lands(world, &l, &mut self.near);
                self.come_down(l);
                After::Foot(self.feet)
            }
        }
    }

    // Input `seq`, pressed in `turn`, moves what there is to move: the figure, the vehicle that one drives, one in the air, or nothing.
    fn take(&mut self, world: &mut World, body: &mut Character, seq: u32, turn: u8, press: &Press) -> (After, f64) {
        let counts = turn == self.turn && !self.is_down(seq);
        match self.aloft {
            Aloft::Waits => return (After::Still, 0.0),
            // (in the air nothing pressed is going on as one faces: a look of 0 would turn one north)
            Aloft::Falls(d) => {
                let counted = if counts { *press } else { fleetair::still_diving(&d) };
                return (self.drop_step(world, d, seq, &counted), 0.0);
            }
            _ => {}
        }
        // (what "nothing pressed" is goes by what one is in: at a stick a look would be the stick)
        let counted = match (&self.ride, self.convoy.mine) {
            _ if counts => *press,
            (Some(r), Some(m)) if m.place == 0 => r.still(press),
            _ => fleet::still(press),
        };
        match self.convoy.mine {
            None => {
                self.step(world, body, &counted);
                (After::Foot(self.feet), 0.0)
            }
            Some(m) if m.place == 0 => self.drive(world, seq, &counted),
            Some(_) => (After::Still, 0.0),
        }
    }

    // The inputs without an answer, from where the figure is now, or the vehicle or the fall from where the server has had it.
    fn walk_kept(&mut self, world: &mut World, body: &mut Character) {
        let from = match (self.convoy.mine, self.base) {
            (None, _) if !matches!(self.aloft, Aloft::No) => match self.air_base {
                Some((from, d)) => {
                    self.aloft = Aloft::Falls(d);
                    self.dive_before = Some(d);
                    self.down_at = None;
                    self.feet = fleetair::feet_of(&d);
                    self.before = self.feet;
                    from
                }
                None => return,
            },
            (None, _) => 0,
            (Some(_), Some((from, ride))) => {
                // (a fall that was still to come is looked for anew)
                if self.fell.map_or(false, |f| f > from) {
                    self.fell = None;
                }
                self.ride = Some(ride);
                self.ride_before = Some(ride);
                from
            }
            (Some(_), None) => return,
        };
        for i in 0..self.kept.len() {
            let k = self.kept[i];
            if k.seq > from {
                self.kept[i].after = self.take(world, body, k.seq, k.turn, &k.press).0;
            }
        }
        // (in the air again: the picture takes up the canopy, so the next landing is one to tell of)
        if let Aloft::Falls(_) = self.aloft {
            self.told_down = None;
            self.landed = None;
        }
    }

    // One input: taken here, kept, and to be sent. False: not now (the server has not said where the figure is, or too many wait).
    pub fn input(&mut self, world: &mut World, body: &mut Character, press: &Press) -> bool {
        if !self.placed {
            return false;
        }
        if self.kept.len() >= KEPT_MOST {
            self.before = self.feet;
            self.ride_before = self.ride;
            self.dive_before = self.falling();
            return false;
        }
        let mut press = *press;
        if self.convoy.mine.is_none() && !self.in_air() {
            press.held |= self.blows.step(self.strikes);
        }
        self.strikes = false;
        press.held |= self.taps;
        self.taps = 0;
        if self.notches != 0 {
            let turned = ((press.held >> 8) as u8 as i8) as i32 + self.notches;
            press.held = (press.held & 0x00ff) | ride::notches(turned.max(-127).min(127) as i8);
            self.notches = 0;
        }
        self.seq += 1;
        let (seq, turn) = (self.seq, self.turn.wrapping_add(self.askew));
        self.broke.clear();
        let (after, bump) = self.take(world, body, seq, turn, &press);
        self.bump = self.bump.max(bump);
        if let (After::Wheel(ride), false) = (&after, self.broke.is_empty()) {
            self.splinters.went_through(world, &self.broke, ride);
        }
        self.kept.push(Kept { seq: seq, press: press, turn: turn, after: after });
        self.out.push((seq, press, turn));
        true
    }

    // In the pilot's seat of an aircraft?
    pub fn at_stick(&self) -> bool {
        self.convoy.mine.map_or(false, |m| m.place == 0 && self.convoy.stand(m.id).map_or(false, |s| fleetair::is_aircraft(s.home.kind)))
    }

    // `dt` seconds have gone by with `press` held. (A world for many must have an eye at the figure, and ahead of the vehicle.)
    pub fn advance(&mut self, world: &mut World, body: &mut Character, press: &Press, dt: f32) {
        let k = exp2(-EASE * dt) as f64;
        for i in 0..3 {
            self.off[i] *= k;
        }
        self.off_turn *= k;
        self.blows.age(dt);
        self.splinters.debris.step(world, dt as f64);
        if !self.placed {
            return;
        }
        let mut press = *press;
        // (frames come oftener than steps: what is tapped or turned at the stick goes with the next input, and only with that one)
        if self.at_stick() {
            self.taps |= press.held & TAPS;
            self.notches += ((press.held >> 8) as u8 as i8) as i32;
            press.held &= 0x00ff;
        }
        let dt = dt * self.rate;
        self.since = (self.since + if self.slow { dt * SLOWER } else { dt }).min(BEHIND_MOST * STEP);
        while self.since >= STEP {
            self.since -= STEP;
            self.input(world, body, &press);
        }
        self.over_bushes(world);
    }

    // The wild bushes that the cars about go over, one's own and the others'.
    fn over_bushes(&mut self, world: &mut World) {
        if let Some(Ride::Car(r)) = self.ride {
            let of = f64::from_bits;
            self.splinters.rolls_over(world, &CarState { speed: of(r.speed), ..CarState::at(of(r.x), of(r.y), of(r.angle)) });
        }
        for r in self.convoy.rolling.iter().filter(|r| r.kind == CAR) {
            self.splinters.rolls_over(world, &CarState { speed: r.speed, ..CarState::at(r.x, r.y, r.angle) });
        }
    }

    // The server's word: after input `answered` the figure was at `feet`.
    pub fn answer(&mut self, world: &mut World, body: &mut Character, answered: u32, feet: &Feet) {
        if self.falls {
            // (the server takes no more inputs in the step in which one comes off: this one it came off with)
            self.falls = false;
            self.fell = Some(answered);
        }
        if !self.placed {
            self.placed = true;
            self.jumped = true;
            self.off = [0.0; 3];
            self.feet = *feet;
            self.before = *feet;
            self.since = 0.0;
            self.settled = (answered, *feet);
            self.kept.retain(|k| k.seq > answered);
            self.walk_kept(world, body);
            return;
        }
        if self.convoy.mine.is_some() {
            // (in a seat the answer says only what is answered: the ride behind it says how the vehicle is)
            let mut here = None;
            for k in self.kept.iter() {
                if let (true, After::Wheel(r)) = (k.seq == answered, k.after) {
                    here = Some(r);
                }
            }
            if self.at_wheel.0 != answered {
                self.at_wheel = (answered, here);
            }
            self.kept.retain(|k| k.seq > answered);
            self.settled = (answered, *feet);
            self.feet = *feet;
            self.before = *feet;
            return;
        }
        if !matches!(self.aloft, Aloft::No) {
            // (in the air as in a seat: the fall behind the answer says where one is)
            let mut here = None;
            for k in self.kept.iter() {
                if let (true, After::Air(d)) = (k.seq == answered, k.after) {
                    here = Some(d);
                }
            }
            if self.at_air.0 != answered {
                self.at_air = (answered, here);
            }
            self.kept.retain(|k| k.seq > answered);
            self.settled = (answered, *feet);
            if let Aloft::Waits = self.aloft {
                self.feet = *feet;
                self.before = *feet;
            }
            return;
        }
        let mut here = self.settled.1;
        let mut done = 0;
        while done < self.kept.len() && self.kept[done].seq <= answered {
            if let After::Foot(f) = self.kept[done].after {
                here = f;
            }
            done += 1;
        }
        self.kept.drain(0..done);
        self.settled = (answered, *feet);
        self.walked += 1;
        let amiss = self.amiss;
        self.amiss = false;
        if let Some(d) = self.short.take() {
            // (the server had one down first: the canopy lies where its figure stands)
            let [x, y, z] = feet.place();
            let fall = d.dive();
            let water = f64::from_bits(feet.depth) > 0.0;
            self.come_down(Landed { x: x, y: y, z: z, yaw: f32::from_bits(feet.yaw), on: if water { skydive::WATER } else { skydive::GROUND }, down: 0.0, ahead: fall.speed_ahead(), speed: 0.0, canopy: fall.open });
        }
        if here == *feet && !amiss {
            return;
        }
        let was = self.figure_at();
        self.feet = *feet;
        self.before = *feet;
        self.walk_kept(world, body);
        let wrong = apart(here.place(), feet.place());
        self.corrected += 1;
        self.worst = self.worst.max(wrong);
        self.ease_from(was);
    }

    // The server's word to a driver: after input `answered` the vehicle `id` was in the state of these bits. False: they are no state.
    pub fn driven(&mut self, world: &mut World, body: &mut Character, answered: u32, id: u32, kind: u8, bits: &[u8]) -> bool {
        if kind == DIVER {
            return self.dived(world, body, answered, bits);
        }
        match self.convoy.mine {
            Some(m) if m.id == id && m.place == 0 => {}
            _ => return true,
        }
        let server = match Ride::from_bytes(kind, bits) {
            Some(r) => r,
            None => return false,
        };
        let here = if self.at_wheel.0 == answered { self.at_wheel.1 } else { None };
        // (a fall that was seen coming by then, and the server has the rider still on)
        let lost = self.fell.map_or(false, |f| f <= answered);
        self.at_wheel = (answered, Some(server));
        self.base = Some((answered, server));
        let compared = here.is_some() || lost;
        self.checked += compared as u32;
        if here == Some(server) && !lost {
            return true;
        }
        let was = self.vehicle_at();
        if compared {
            let had = here.or(self.ride).unwrap_or(server);
            let (a, b) = (pose(&had), pose(&server));
            self.corrected += 1;
            self.off_wheel += 1;
            self.worst = self.worst.max(apart([a[0], a[1], a[2]], [b[0], b[1], b[2]]));
        }
        if lost {
            self.fell = None;
        }
        self.walk_kept(world, body);
        self.ease_vehicle(was);
        true
    }

    // The server's word to one in the air: after input `answered` one fell so. False: the bits are no fall.
    fn dived(&mut self, world: &mut World, body: &mut Character, answered: u32, bits: &[u8]) -> bool {
        if let Aloft::No = self.aloft {
            return true;
        }
        let server = match DiveRide::get(bits) {
            Some(d) if d.sound() => d,
            _ => return false,
        };
        let first = matches!(self.aloft, Aloft::Waits);
        let here = if self.at_air.0 == answered { self.at_air.1 } else { None };
        // (down here by then, and the server still has one in the air)
        let early = self.down_at.map_or(false, |s| s <= answered);
        self.at_air = (answered, Some(server));
        self.air_base = Some((answered, server));
        let compared = !first && (here.is_some() || early);
        self.checked += compared as u32;
        if !first && here == Some(server) && !early {
            return true;
        }
        let was = self.figure_at();
        if compared {
            let had = here.map_or(self.feet, |d| fleetair::feet_of(&d));
            self.corrected += 1;
            self.off_air += 1;
            self.worst = self.worst.max(apart(had.place(), fleetair::feet_of(&server).place()));
        }
        self.walk_kept(world, body);
        if !first {
            self.ease_from(was);
        }
        true
    }

    // The server says of a thing that cars knock down how it is: 0 it stands again, 1 it has just been broken, 2 it lies.
    pub fn broke(&mut self, world: &mut World, body: &mut Character, how: u8, t: &Thing) {
        if how == 1 {
            let at = self.feet.place();
            self.splinters.told(world, t, &self.convoy, (at[0], at[1]));
        }
        if world.fell(t, how != 0) {
            self.rewalk(world, body);
        }
    }

    // A door or a vehicle is another way now: what has been walked or driven since the last answer is done again, as the server will have it.
    pub fn rewalk(&mut self, world: &mut World, body: &mut Character) {
        if !self.placed {
            return;
        }
        if self.convoy.mine.is_some() {
            let was = self.vehicle_at();
            self.walk_kept(world, body);
            self.ease_vehicle(was);
            return;
        }
        if !matches!(self.aloft, Aloft::No) {
            let was = self.figure_at();
            self.walk_kept(world, body);
            self.ease_from(was);
            return;
        }
        let was = self.shown().at;
        let (feet, before) = (self.feet, self.before);
        self.feet = self.settled.1;
        self.before = self.feet;
        self.walk_kept(world, body);
        if self.feet == feet {
            self.before = before;
            return;
        }
        self.ease_from(was);
    }

    // Where one's own vehicle is shown (x, y, height and heading): between its last two steps, with what is left of a correction.
    pub fn vehicle_at(&self) -> Option<[f64; 4]> {
        let now = self.ride?;
        let t = (self.since / STEP).max(0.0).min(1.0) as f64;
        let (a, b) = (pose(&self.ride_before.unwrap_or(now)), pose(&now));
        Some([mix(a[0], b[0], t) + self.off[0], mix(a[1], b[1], t) + self.off[1], mix(a[2], b[2], t) + self.off[2], turned(a[3], b[3], t) + self.off_turn])
    }

    // And what is seen of a vehicle that was at `was` goes over to where it is now.
    fn ease_vehicle(&mut self, was: Option<[f64; 4]>) {
        self.off = [0.0; 3];
        self.off_turn = 0.0;
        let (was, now) = match (was, self.vehicle_at()) {
            (Some(w), Some(n)) => (w, n),
            _ => return,
        };
        for i in 0..3 {
            self.off[i] = was[i] - now[i];
        }
        self.off_turn = wrap64(was[3] - now[3]);
        if self.off[0].abs() + self.off[1].abs() + self.off[2].abs() > JUMP {
            self.jumped = true;
            self.off = [0.0; 3];
            self.off_turn = 0.0;
        }
    }

    // The car that one drives, as it is to be drawn.
    pub fn car_shown(&self) -> Option<CarRide> {
        let (now, at) = match (self.ride, self.vehicle_at()) {
            (Some(Ride::Car(r)), Some(at)) => (r, at),
            _ => return None,
        };
        let was = match self.ride_before {
            Some(Ride::Car(r)) => r,
            _ => now,
        };
        let t = (self.since / STEP).max(0.0).min(1.0) as f64;
        let f = f64::from_bits;
        let part = |a: u64, b: u64| mix(f(a), f(b), t).to_bits();
        Some(CarRide { x: at[0].to_bits(), y: at[1].to_bits(), z: at[2].to_bits(), angle: at[3].to_bits(), speed: part(was.speed, now.speed), steer: part(was.steer, now.steer), pitch: part(was.pitch, now.pitch), roll: part(was.roll, now.roll), style: now.style })
    }

    // The boat that one rows or steers, as it is to be drawn: between its last two steps, moved by what is left of a correction.
    pub fn boat_shown(&self) -> Option<BoatRide> {
        let (now, at) = match (self.ride, self.vehicle_at()) {
            (Some(Ride::Boat(r)), Some(at)) => (r, at),
            _ => return None,
        };
        let was = match self.ride_before {
            Some(Ride::Boat(r)) => r,
            _ => now,
        };
        let t = (self.since / STEP).max(0.0).min(1.0) as f64;
        let f = f64::from_bits;
        let part = |a: u64, b: u64| mix(f(a), f(b), t).to_bits();
        // (the stroke goes round: at its end it is back at 0, and it is there too from the step in which the oars are let go)
        let turn = 6.283185307179586;
        let (from, to) = (f(was.stroke), f(now.stroke));
        let stroke = if f(now.engine) == 0.0 {
            to
        } else {
            let s = mix(from, if to < from { to + turn } else { to }, t);
            if s >= turn { s - turn } else { s }
        };
        Some(BoatRide { x: at[0].to_bits(), y: at[1].to_bits(), angle: at[3].to_bits(), vx: part(was.vx, now.vx), vy: part(was.vy, now.vy), rate: part(was.rate, now.rate), wheel: part(was.wheel, now.wheel), engine: part(was.engine, now.engine), stroke: stroke.to_bits(), stuck: now.stuck, strokes: now.strokes, kind: now.kind })
    }

    // The bicycle that one rides: its last two steps, moved by what is left of a correction, and how far from the first to the second.
    pub fn saddle(&self) -> Option<(BikeState, BikeState, f64)> {
        let now: BikeRide = match self.ride {
            Some(Ride::Bike(r)) => r,
            _ => return None,
        };
        let was = match self.ride_before {
            Some(Ride::Bike(r)) => r,
            _ => now,
        };
        let moved = |r: &BikeRide| {
            let mut s = r.state();
            s.x += self.off[0];
            s.y += self.off[1];
            s.z += self.off[2];
            s.angle += self.off_turn;
            s
        };
        Some((moved(&was), moved(&now), (self.since / STEP).max(0.0).min(1.0) as f64))
    }

    // What is seen of a figure that was at `was` goes over to where it is now.
    fn ease_from(&mut self, was: [f64; 3]) {
        self.off = [0.0; 3];
        let now = self.figure_at();
        for i in 0..3 {
            self.off[i] = was[i] - now[i];
        }
        if self.off[0].abs() + self.off[1].abs() + self.off[2].abs() > JUMP {
            self.jumped = true;
            self.off = [0.0; 3];
        }
    }

    // The figure between its last two steps.
    pub fn shown(&self) -> Shown {
        let t = (self.since / STEP).max(0.0).min(1.0);
        let (a, b) = (self.before.place(), self.feet.place());
        let turn = |a: u32, b: u32| -> f32 {
            let (a, b) = (f32::from_bits(a), f32::from_bits(b));
            wrap_angle(a + wrap_angle(b - a) * t)
        };
        let (s0, s1) = (f32::from_bits(self.before.speed), f32::from_bits(self.feet.speed));
        let mut at = [0.0; 3];
        for i in 0..3 {
            at[i] = mix(a[i], b[i], t as f64) + self.off[i];
        }
        Shown { at: at, yaw: turn(self.before.yaw, self.feet.yaw), speed: s0 + (s1 - s0) * t, aside: turn(self.before.aside, self.feet.aside), legs: f32::from_bits(self.feet.legs), state: self.feet.state }
    }
}

impl Character {
    // The figure as it is to be drawn; the rest of a frame goes on from there (animate, float, the camera).
    pub fn show_as(&mut self, s: &Shown, world: &World) {
        self.x = s.at[0];
        self.y = s.at[1];
        self.z = s.at[2];
        self.yaw = s.yaw;
        self.speed = s.speed;
        self.aside = s.aside;
        self.legs = s.legs;
        self.swimming = s.state & walker::SWIMS != 0;
        self.wading = s.state & walker::WADES != 0;
        self.back = s.state & walker::BACK != 0;
        self.sneaking = s.state & walker::SNEAKS != 0;
        self.climbing = s.state & walker::CLIMBS != 0;
        self.depth = world.water_over(self.x, self.y);
        self.limp = false;
        self.fresh = false;
    }
}
