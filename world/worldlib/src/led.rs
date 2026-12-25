// led - the player's own figure when a server decides where it is (docs/design/multiplayer.md). It goes at once, by the server's own step
// (walker.rs): every thirtieth of a second one input is taken, walked here and handed out to be sent. The inputs that the server has not
// answered are kept with where each ended. An answer says where the figure was after one of them; if that is not where it was here, the
// figure starts from the server's place and walks the rest again, and what is seen of the difference is eased away.

use fang::math::exp2;
use survival::bag::{self, Bag, Cell, Entry};

use crate::character::{wrap_angle, Character};
use crate::convoy::Convoy;
use crate::doorways::DoorName;
use crate::obstacle::Obstacle;
use crate::shelves::{Shelves, Target};
use crate::standin::Blows;
use crate::walker::{self, Feet, Press, STEP};
use crate::world::World;

const KEPT_MOST: usize = 60; // inputs without an answer (2 s): with more the figure stands and waits
const BEHIND_MOST: f32 = 5.0; // steps made up after a slow frame; what is more is let go
const EASE: f32 = 15.0; // halvings a second of a difference: a tenth is left after a fifth of a second
const QUEUE_SEEN: u32 = 15; // answers (a second): if inputs waited at the server in every one of them, the line has none left to give, and
const SLOWER: f32 = 0.95; // the clock here goes slower until they are used up. (It may also just be a fast clock.)
const JUMP: f64 = 200.0; // game units (6 m): a difference larger than this is not eased but shown

#[derive(Clone, Copy)]
struct Kept {
    seq: u32,
    press: Press,
    after: Feet,
}

// What a player wants done, which only the server does.
#[derive(Clone, Copy, PartialEq)]
pub enum Wish {
    Door { name: DoorName, open: bool },
    Take { lot_x: u64, lot_y: u64, id: u64, want: u8 }, // a thing of a house, or a front of one (shelves.rs, FRONT_ID): 1 opens it, 0 shuts it
    // `n` of what is in a cell go to another one. A cell of place bag::LYING is one of the garment `id` that is open where it lies (else 0).
    Move { id: u32, from: Cell, to: Cell, turned: bool, n: u16 },
    Drop { from: Cell }, // what is in a cell of one's own, to lie on the ground with all that is in it
    Pick { id: u32, to: Option<(Cell, bool)> }, // a thing on the ground: into that cell (turned or not), or wherever there is room
    Open { id: u32 }, // what is in a garment on the ground is to be told; 0: no more
}

// What is in the garment that one looks into where it lies, as the server says: first the garment, in the hands, then its things, each in
// its cell of the grid INSIDE + HANDS. (bag::LYING names those cells in a Wish.)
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
    pub out: Vec<(u32, Press)>, // to be sent, oldest first; whoever sends them empties it
    off: [f64; 3], // what is left to ease away
    pub corrected: u32, // answers that were not what was walked here,
    pub worst: f64,     // and the largest difference so far, game units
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
    pub looking: u32, // the garment on the ground that one has asked to look into (0: none),
    pub cargo: Option<Cargo>, // and what the server says is in it
    pub bag_open: bool, // its window is: E does nothing then
    pub strikes: bool, // the player wants a blow with the fists: it comes in the next step if it may (standin.rs)
    pub blows: Blows, // those there have been
    pub convoy: Convoy, // what one sits in, and the vehicles that roll
    pub(crate) pressed: bool, // E was down in the last frame
    queue: u32,     // answers in a row that found inputs waiting
    near: Vec<Obstacle>,
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl Led {
    pub fn new() -> Led {
        let n = Feet::nowhere();
        let mut shelves = Shelves::new(0);
        shelves.shared = true;
        Led { stamp: 0, placed: false, feet: n, before: n, since: 0.0, seq: 0, settled: (0, n), kept: Vec::new(), out: Vec::new(), off: [0.0; 3], corrected: 0, worst: 0.0, jumped: false, sneaks: false, slow: false, rate: 1.0, door: None, target: None, wishes: Vec::new(), shelves: shelves, bag: Bag::empty(), told: false, looking: 0, cargo: None, bag_open: false, strikes: false, blows: Blows::new(), convoy: Convoy::new(), pressed: false, queue: 0, near: Vec::new() }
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
        self.looking = 0;
        self.cargo = None;
        self.convoy.forget();
        self.slow = false;
        self.queue = 0;
    }

    // The server has taken the figure away and will say where it is now. What it has not answered yet it may still take, there.
    pub fn taken(&mut self) {
        self.placed = false;
        self.strikes = false;
        self.wishes.clear();
        self.door = None;
        self.target = None;
        self.looking = 0;
        self.cargo = None;
    }

    // ---- what one asks to have done with one's things (the server does it, and tells what is so then)

    // What is in one cell goes to another: a move, a stack onto its like, onto the body (worn) or into the hands (held). Cells of place
    // bag::LYING are those of the garment that is open where it lies.
    pub fn drag(&mut self, from: Cell, to: Cell, turned: bool, n: u16) {
        let id = if from.place == bag::LYING || to.place == bag::LYING { self.looking } else { 0 };
        self.wishes.push(Wish::Move { id: id, from: from, to: to, turned: turned, n: n });
    }

    // Looks into the garment `id` that lies on the ground; 0: no more.
    pub fn look_into(&mut self, id: u32) {
        if id != self.looking {
            self.cargo = None;
        }
        if id != 0 || self.looking != 0 {
            self.wishes.push(Wish::Open { id: id });
        }
        self.looking = id;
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

    fn step(&mut self, world: &mut World, body: &mut Character, press: &Press) {
        let c = self.feet.chunk();
        world.settle(c[0], c[1], walker::NEAR);
        self.before = self.feet;
        walker::walk(world, body, &mut self.feet, press, &mut self.near);
    }

    // The inputs without an answer, from where the figure is now.
    fn walk_kept(&mut self, world: &mut World, body: &mut Character) {
        for i in 0..self.kept.len() {
            let press = self.kept[i].press;
            self.step(world, body, &press);
            self.kept[i].after = self.feet;
        }
    }

    // `dt` seconds have gone by with `press` held. (A world for many must have an eye at the figure.)
    pub fn advance(&mut self, world: &mut World, body: &mut Character, press: &Press, dt: f32) {
        let k = exp2(-EASE * dt) as f64;
        for i in 0..3 {
            self.off[i] *= k;
        }
        self.blows.age(dt);
        if !self.placed {
            return;
        }
        let dt = dt * self.rate;
        self.since = (self.since + if self.slow { dt * SLOWER } else { dt }).min(BEHIND_MOST * STEP);
        while self.since >= STEP {
            self.since -= STEP;
            if self.kept.len() >= KEPT_MOST {
                self.before = self.feet;
                continue;
            }
            let mut press = *press;
            press.held |= self.blows.step(self.strikes);
            self.strikes = false;
            self.step(world, body, &press);
            self.seq += 1;
            self.kept.push(Kept { seq: self.seq, press: press, after: self.feet });
            self.out.push((self.seq, press));
        }
    }

    // The server's word: after input `answered` the figure was at `feet`.
    pub fn answer(&mut self, world: &mut World, body: &mut Character, answered: u32, feet: &Feet) {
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
        let mut here = self.settled.1;
        let mut done = 0;
        while done < self.kept.len() && self.kept[done].seq <= answered {
            here = self.kept[done].after;
            done += 1;
        }
        self.kept.drain(0..done);
        self.settled = (answered, *feet);
        if here == *feet {
            return;
        }
        let was = self.shown().at;
        self.feet = *feet;
        self.before = *feet;
        self.walk_kept(world, body);
        let (a, b) = (here.place(), feet.place());
        let wrong = ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]) + (a[2] - b[2]) * (a[2] - b[2])).sqrt();
        self.corrected += 1;
        self.worst = self.worst.max(wrong);
        self.ease_from(was);
    }

    // A door is another way now: what has been walked since the last answer is walked again, as the server will have it.
    pub fn rewalk(&mut self, world: &mut World, body: &mut Character) {
        if !self.placed {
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

    // What is seen of a figure that was at `was` goes over to where it is now.
    fn ease_from(&mut self, was: [f64; 3]) {
        self.off = [0.0; 3];
        let now = self.shown().at;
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
