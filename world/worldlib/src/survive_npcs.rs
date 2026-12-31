// survive_npcs - people who are not players, in the world (docs/design/npcs.md), FANG_NPCS: who there is (Npcs, in Survival) and one step of each. An NPC is
// a second player: its figure takes the shared step on foot (walker::walk) at its own 30 steps a second, it has needs and a bag, and its shots and
// blows go by the same rules. What it does with its hands is decided by its driver, from a View and nothing else (survival::npcio).
//
// One step of one NPC: it looks and listens (survive_npceyes.rs), its way is brought up to date (survive_npcways.rs), what it knows is put into its View, the
// driver answers with Controls, and the body does that: moves here, shoots and strikes in survive_npchands.rs, takes and builds in survive_npcday.rs. Who
// comes and goes, and the console's `npc`: survive_npccome.rs. Off (Npcs::on), nothing of all this runs, and no dice are drawn. All see everybody as
// they were when the step began, so that nobody has an advantage from their place in the list. Owner: the NPC slice.

use fang::math::atan2;
use fang::rng::Rng;
use survival::bag::Bag;
use survival::item::{self, ItemId};
use survival::needs::{End, Exertion, Needs, BLEED_CLOT};
use survival::npc::{self, Level, Nature, Role, Skill, Skills};
use survival::npcio::{Controls, View, BARE, BLADE, GO_ON, GUN, NOTHING, PLACES, STAY};
use survival::npcmind::{self, Script};
use survival::senses;
use survival::weapon;

use crate::airdrop::Air;
use crate::character::{wrap_angle, Character};
use crate::digest::Mix as Print;
use crate::feet::{self, Feet, Press};
use crate::obstacle::Obstacle;
use crate::people::{Mien, Outfit};
use crate::skydive::Landed;
use crate::survive::{EventKind, Step, Survival, CHEST};
use crate::survive_collapse;
use crate::survive_npccome::Comings;
use crate::survive_npcday::Day;
use crate::survive_npceyes::{Eyes, Heard};
use crate::survive_npchands::Hands;
use crate::survive_npcways::{Going, Ways};
use crate::walker;
use crate::world::World;

pub const STEP: f64 = 1.0 / 30.0;
const LATE: f64 = 4.0 * STEP; // a slow frame makes up for no more than this
pub const PLAYER: u32 = 1; // the player's number among the people; NPCs begin at FIRST
pub const FIRST: u32 = 100;
pub const AWAKE: f64 = 4200.0; // game units from the player: farther off they stand still where they are
const PITCH: f32 = 1.2;
const CROUCH: f64 = 6.0; // of the way down or up in a second
const ROOM_BETWEEN: f64 = 22.0; // two people keep this far apart
const AT_WORK: f32 = 0.25; // radians a step it turns to what it works on
const VEERS: f32 = 0.08; // and its course to where it walks
pub const LIES: f64 = 240.0; // seconds a dead one stays

// Who decides what an NPC does.
pub enum Driver {
    Script(Box<Script>), // npcmind.rs
    // A function of one's own, and what it remembers between two steps: where a small model goes (docs/design/npcs.md, "Hooking up a model")
    Own(fn(&View, &mut Vec<f32>) -> Controls, Vec<f32>),
    // Whoever steps the game reads Npc::view after a step and writes Npc::controls for the next
    Outside,
}

// Somewhere to go, as the eyes and the day's work offer it: a Place before it is seen from somewhere.
#[derive(Clone, Copy, PartialEq)]
pub struct Spot {
    pub what: u8, // npcio's COVER, THING ...
    pub id: u32,
    pub at: [f64; 3],
    pub worth: f64,
    pub side: i8,
}

pub struct Npc {
    pub id: u32,
    pub name: u8, // npc::GIVEN
    pub role: Role,
    pub nature: Nature,
    pub level: Level,
    pub skill: Skill,
    pub band: u32,  // 0: alone
    pub number: u8, // its own in it; 0 leads
    pub age: f64,   // seconds here
    // ---- the body
    pub feet: Feet,
    pub before: Feet, // a step ago: the picture is between the two
    pub within: bool, // it is in an open house
    pub air: Air,     // in a round's aeroplane, or jumped out of it (airdrop.rs)
    pub look: f32,    // where it looks: a yaw,
    pub pitch: f32,   // and how far up
    pub crouch: f64,  // 0 up .. 1 sneaking
    pub course: f32,  // where it has been walking of late, a yaw: whoever follows it walks behind that, not behind where it looks
    pub sprints: bool,
    pub strolls: bool, // it walks upright, no faster than a player sneaks (stage.rs asks for it)
    pub aims: bool,
    pub needs: Needs,
    pub bag: Bag,
    pub hands: Hands,
    pub step_t: f64, // seconds until its next footstep is heard
    pub dead: bool,
    pub down: f64, // seconds since
    pub burn: f64, // seconds it still burns (survive_fire.rs)
    pub killer: u32, // who did it: PLAYER, another's number, or 0
    pub hurt_by: (u32, f64), // who hurt it last, and when (age)
    // ---- the head
    pub eyes: Eyes,
    pub going: Going,
    pub day: Day,
    pub view: View,
    pub driver: Driver,
    pub controls: Controls,
    pub said: u8, // npcio::WARN ...
    pub said_t: f64, // seconds the words still stand over its head
    pub rng: Rng,
    pub wears: Option<Outfit>, // squad.rs: how it is drawn, whatever its bag says,
    pub hidden: bool,          // and that it is not drawn at all
    pub mien: Mien,            // a scene's: its head turned, a smile
}

impl Npc {
    // Not on its feet yet: in the aeroplane, or on its way down.
    pub fn aloft(&self) -> bool {
        self.air != Air::No
    }

    // What stands in the list while one takes its step.
    pub fn nobody() -> Npc {
        Npc {
            id: 0,
            name: 0,
            role: Role::Fighter,
            nature: Nature::Friendly,
            level: Level::Rookie,
            skill: Skill::of(Level::Rookie),
            band: 0,
            number: 0,
            age: 0.0,
            feet: Feet::nowhere(),
            before: Feet::nowhere(),
            within: false,
            air: Air::No,
            look: 0.0,
            pitch: 0.0,
            crouch: 0.0,
            course: 0.0,
            sprints: false,
            strolls: false,
            aims: false,
            needs: Needs::new(),
            bag: Bag::empty(),
            hands: Hands::new(),
            step_t: 0.0,
            dead: true,
            down: 0.0,
            burn: 0.0,
            killer: 0,
            hurt_by: (0, 0.0),
            eyes: Eyes::new(),
            going: Going::new(),
            day: Day::new(),
            view: View::new(Role::Fighter, Nature::Friendly),
            driver: Driver::Outside,
            controls: Controls::still(),
            said: NOTHING,
            said_t: 0.0,
            rng: Rng::new(1),
            wears: None,
            mien: Mien::none(),
            hidden: false,
        }
    }

    // Controls::goal, of the places its eyes offer now.
    fn goes(&mut self, goal: u8) {
        if goal == STAY {
            self.going.stop();
        } else if goal != GO_ON && (goal as usize) < PLACES {
            if let Some(spot) = self.eyes.offered(goal as usize) {
                self.going.go_to(spot);
            }
        }
    }

    pub fn place(&self) -> [f64; 3] {
        self.feet.place()
    }

    // Somewhere in the air.
    pub(crate) fn put(&mut self, at: [f64; 3], yaw: f32) {
        self.feet.x = at[0].to_bits();
        self.feet.y = at[1].to_bits();
        self.feet.z = at[2].to_bits();
        self.feet.yaw = yaw.to_bits();
        self.feet.speed = 0.0f32.to_bits();
        self.look = yaw;
    }

    // Where its shots and blows come from, and what others look at.
    pub fn chest(&self) -> [f64; 3] {
        let p = self.feet.place();
        [p[0], p[1], p[2] + CHEST - 10.0 * self.crouch]
    }

    pub fn eye(&self) -> [f64; 3] {
        let p = self.feet.place();
        [p[0], p[1], p[2] + weapon::EYE_HEIGHT * npc::stature(self.crouch, 0.0)]
    }

    pub fn speed(&self) -> f64 {
        f32::from_bits(self.feet.speed) as f64
    }

    pub fn swims(&self) -> bool {
        self.feet.state & feet::SWIMS != 0
    }

    // What it is about, in a word.
    pub fn mood(&self) -> &'static str {
        match &self.driver {
            Driver::Script(s) => npcmind::mood_name(s.mood),
            _ => "driven",
        }
    }

    pub fn climbs(&self) -> bool {
        self.feet.state & feet::CLIMBS != 0
    }

    fn mix(&self, m: &mut Print) {
        m.int(self.id as i64);
        m.flag(self.dead);
        m.word(self.feet.x);
        m.word(self.feet.y);
        m.word(self.feet.z);
        m.word(self.feet.yaw as u64);
        m.word(self.feet.speed as u64);
        m.real(self.look);
        m.real(self.pitch);
        m.long(self.crouch);
        m.long(self.needs.health);
        m.long(self.needs.stamina);
        m.word(self.rng.state as u64);
        m.int(self.bag.list.len() as i64);
        self.hands.mix(m);
    }
}

// Anybody a person can see, shoot at or be bitten beside: the player and the NPCs, as they were when the step began.
#[derive(Clone, Copy)]
pub struct Person {
    pub who: u32, // PLAYER, or an NPC's number
    pub band: u32,
    pub nature: Nature,
    pub at: [f64; 3], // the feet
    pub v: [f64; 2],  // units a second
    pub look: f32,
    pub pitch: f32,
    pub stature: f64, // npc::stature
    pub holds: u8,    // npcio::GUN ...
    pub aims: bool,
    pub lit: bool, // carries a light, or has just shot
}

impl Person {
    pub fn chest(&self) -> [f64; 3] {
        [self.at[0], self.at[1], self.at[2] + CHEST * self.stature]
    }

    pub fn head(&self) -> [f64; 3] {
        [self.at[0], self.at[1], self.at[2] + 55.0 * self.stature]
    }
}

// The circle of a round of last one standing.
#[derive(Clone, Copy)]
pub struct Circle {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub shrinks: f64, // units a second
    pub least: f64,
    pub hurts: f64, // health a second from who is outside
    pub next: Option<Next>, // a round of battle royale
}

// The circle that comes, which everybody has on the map: its middle and radius, and the seconds until the present one begins to close.
#[derive(Clone, Copy)]
pub struct Next {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub left: f64,
}

pub struct Npcs {
    pub on: bool,
    pub list: Vec<Npc>,
    pub skills: Skills,
    pub watch: bool,  // the console's: what they know stands over their heads
    pub ghost: bool,  // the arena's: the player is not there, for people as for zombies
    pub reach: f64,   // how far from the player they are awake (AWAKE)
    pub people: Vec<Person>,
    pub was: [f64; 2], // the player a step ago
    pub body: Option<Character>, // takes the steps of all of them
    pub cloths: Vec<(Landed, f32, u8)>, // the canopies of those who came down: where, seconds since, whose colours
    pub near: Vec<Obstacle>,
    pub ways: Ways,
    pub heard: Vec<Heard>, // the noises since the last step
    pub zone: Option<Circle>,
    pub comes: Comings,
    pub tick: u32,
    pub left: f64, // of the time that has passed, not stepped yet
    pub next_id: u32,
    pub next_band: u32,
    pub fallen: u32, // dead so far,
    pub slain: u32,  // by the player
    pub rng: Rng,
}

impl Npcs {
    pub fn new(seed: u32) -> Npcs {
        Npcs { on: false, list: Vec::new(), skills: Skills::new(), watch: false, ghost: false, reach: AWAKE, people: Vec::new(), was: [0.0, 0.0], body: None, cloths: Vec::new(), near: Vec::new(), ways: Ways::new(), heard: Vec::new(), zone: None, comes: Comings::new(seed ^ 0x3a1d), tick: 0, left: 0.0, next_id: FIRST, next_band: 1, fallen: 0, slain: 0, rng: Rng::new(seed | 1) }
    }

    // Where in the list number `id` is; None: gone, or it is the one that takes its step now.
    pub fn at(&self, id: u32) -> Option<usize> {
        for i in 0..self.list.len() {
            if self.list[i].id == id {
                return Some(i);
            }
        }
        None
    }

    pub fn person(&self, who: u32) -> Option<Person> {
        for p in self.people.iter() {
            if p.who == who {
                return Some(*p);
            }
        }
        None
    }

    pub fn alive(&self) -> usize {
        let mut n = 0;
        for one in self.list.iter() {
            if !one.dead {
                n += 1;
            }
        }
        n
    }

    // How far the picture is between the last step and the one before, 0..1.
    pub fn between(&self) -> f64 {
        (self.left / STEP).max(0.0).min(1.0)
    }

    // For Game::fingerprint, only when there can be any.
    pub(crate) fn mix(&self, m: &mut Print) {
        m.int(self.next_id as i64);
        m.long(self.left);
        m.word(self.rng.state as u64);
        self.comes.mix(m);
        for n in self.list.iter() {
            n.mix(m);
        }
    }
}

// One to come: Survival::npc_spawn.
#[derive(Clone, Copy)]
pub struct Newcomer {
    pub role: Role,
    pub nature: Nature,
    pub level: Level,
    pub band: u32,
    pub number: u8,
    pub at: [f64; 3], // the height counts only indoors: else it is put on the ground
    pub indoors: bool,
    pub yaw: f32,
    pub kit: bool, // with what one of its kind carries; else with nothing
}

// Clothes with room in them, and nothing else.
pub(crate) fn dress(bag: &mut Bag) {
    *bag = Bag::empty();
    bag.add(item::JACKET, 1);
    bag.add(item::CARGO_PANTS, 1);
    bag.add(item::DAYPACK, 1);
}

fn byte(v: f32) -> u8 {
    (v * 127.0 + 128.5).floor().max(1.0).min(255.0) as u8
}

impl Survival {
    // Puts one into the world, driven by the script. Its number.
    pub fn npc_spawn(&mut self, world: &World, c: Newcomer) -> u32 {
        let id = self.npcs.next_id;
        self.npcs.next_id += 1;
        let mut rng = Rng::new(self.npcs.rng.next_u32() ^ id);
        let mut n = Npc::nobody();
        n.id = id;
        n.name = (rng.next_u32() % npc::GIVEN.len() as u32) as u8;
        n.role = c.role;
        n.nature = c.nature;
        n.level = c.level;
        n.skill = self.npcs.skills.of[c.level.index()];
        n.band = c.band;
        n.number = c.number;
        n.dead = false;
        n.look = c.yaw;
        n.course = c.yaw;
        n.needs.pace = self.mode.appetite;
        n.view = View::new(c.role, c.nature);
        if self.npcs.body.is_none() {
            self.npcs.body = Some(Character::new());
        }
        let body = match self.npcs.body.as_mut() {
            Some(b) => b,
            None => return 0,
        };
        body.place(c.at[0], c.at[1], c.yaw);
        if c.indoors {
            body.z = c.at[2];
        }
        body.ground(world);
        body.speed = 0.0;
        body.sneaking = false;
        n.feet = body.feet();
        n.before = n.feet;
        n.within = c.indoors;
        dress(&mut n.bag);
        if c.kit {
            for what in npc::clothes(c.role, [rng.next_f32() as f64, rng.next_f32() as f64, rng.next_f32() as f64]) {
                n.bag.dress(what);
            }
            let rolls = [rng.next_f32() as f64, rng.next_f32() as f64, rng.next_f32() as f64];
            for (what, count) in npc::kit(c.role, c.level, self.arms, rolls) {
                n.bag.add(what, count);
            }
            self.npc_ready(&mut n);
        }
        n.driver = Driver::Script(Box::new(Script::new(n.skill, c.role, c.nature, rng.next_u32())));
        n.rng = rng;
        self.npcs.list.push(n);
        id
    }

    // What it has is taken from it, but for its clothes, and it gets this instead, the best gun in its hands and loaded.
    pub fn npc_gives(&mut self, id: u32, what: &[(ItemId, u16)]) {
        if let Some(i) = self.npcs.at(id) {
            let mut n = std::mem::replace(&mut self.npcs.list[i], Npc::nobody());
            dress(&mut n.bag);
            for w in what {
                n.bag.add(w.0, w.1);
            }
            n.hands = Hands::new();
            self.npc_ready(&mut n);
            self.npcs.list[i] = n;
        }
    }

    // The arena's: nobody is left, and all that follows is decided by `seed`.
    pub fn npcs_reset(&mut self, seed: u32) {
        self.npcs.list.clear();
        self.npcs.people.clear();
        self.npcs.heard.clear();
        self.npcs.cloths.clear();
        self.npcs.zone = None;
        self.npcs.next_id = FIRST;
        self.npcs.next_band = 1;
        self.npcs.fallen = 0;
        self.npcs.tick = 0;
        self.npcs.rng = Rng::new(seed.wrapping_mul(0x9e37_79b1) | 1);
        self.foes.noises.clear();
        self.fight.rounds.clear();
        self.loot.bodies.clear();
        self.events.clear();
        self.fight.sent.clear();
    }

    // The arena's step, STEP seconds: NPCs and their rounds, without a player, zombies or anything to look at.
    pub fn npcs_alone(&mut self, world: &mut World) {
        self.events.clear();
        self.fight.sent.clear();
        for n in self.foes.noises.iter() {
            self.npcs.heard.push(Heard { x: n.x, y: n.y, z: n.z, radius: n.radius });
        }
        self.foes.noises.clear();
        self.npcs.tick = self.npcs.tick.wrapping_add(1);
        self.npcs_once(world);
        self.rounds_step(STEP * 0.5, world);
        self.rounds_step(STEP * 0.5, world);
    }

    // All of them, once a frame, after the zombies.
    pub(crate) fn npcs_step(&mut self, s: &Step, world: &mut World) {
        if !self.npcs.on {
            return;
        }
        self.npcs_come(s, world);
        self.npcs.left = (self.npcs.left + s.dt).min(LATE);
        while self.npcs.left >= STEP {
            self.npcs.left -= STEP;
            self.npcs.tick = self.npcs.tick.wrapping_add(1);
            self.npcs_once(world);
        }
    }

    fn npcs_once(&mut self, world: &mut World) {
        self.npcs_people();
        if let Some(z) = self.npcs.zone.as_mut() {
            z.radius = (z.radius - z.shrinks * STEP).max(z.least);
        }
        let n = self.npcs.list.len();
        for k in 0..n {
            // (who is first in the list is last in every other step)
            let i = if self.npcs.tick & 1 == 0 { k } else { n - 1 - k };
            self.npc_once(world, i);
        }
        self.npcs.heard.clear();
        self.npcs.list.retain(|n| !n.dead || n.down < LIES);
    }

    // Who there is, as this step finds them.
    fn npcs_people(&mut self) {
        self.npcs.people.clear();
        let p = self.player;
        if !self.dead && !self.unseen() {
            let d = weapon::def(self.weapon());
            let holds = if d.gun { GUN } else if self.weapon() != weapon::FISTS { BLADE } else { BARE };
            let v = [(p.x - self.npcs.was[0]) / STEP, (p.y - self.npcs.was[1]) / STEP];
            let fast = v[0] * v[0] + v[1] * v[1] > 4.0e6; // (put elsewhere, not walked)
            self.npcs.people.push(Person {
                who: PLAYER,
                band: 0,
                nature: Nature::Wary,
                at: [p.x + p.aside[0], p.y + p.aside[1], p.z],
                v: if fast { [0.0, 0.0] } else { v },
                look: if p.aiming { self.gaze } else { p.yaw },
                pitch: 0.0,
                stature: npc::stature(if p.sneaking { 1.0 } else { 0.0 }, p.low),
                holds: holds,
                aims: p.aiming && d.gun,
                lit: (self.torch && self.clock.is_night()) || self.fight.shot < 0.6,
            });
        }
        self.npcs.was = [p.x, p.y];
        for i in 0..self.npcs.list.len() {
            let n = &self.npcs.list[i];
            if n.dead || matches!(n.air, Air::Aboard { .. }) {
                continue;
            }
            let (a, b) = (n.feet.place(), n.before.place());
            let d = weapon::def(n.hands.weapon);
            self.npcs.people.push(Person {
                who: n.id,
                band: n.band,
                nature: n.nature,
                at: a,
                v: [(a[0] - b[0]) / STEP, (a[1] - b[1]) / STEP],
                look: n.look,
                pitch: n.pitch,
                stature: npc::stature(n.crouch, 0.0),
                holds: if d.gun { GUN } else if n.hands.weapon != weapon::FISTS { BLADE } else { BARE },
                aims: n.aims && d.gun,
                lit: n.hands.shot < 0.6,
            });
        }
    }

    // Is the world there round this one, and is the player near enough for it to matter?
    pub(crate) fn npc_awake(&self, world: &World, n: &Npc) -> bool {
        let p = n.feet.place();
        let (dx, dy) = (p[0] - self.player.x, p[1] - self.player.y);
        if dx * dx + dy * dy > self.npcs.reach * self.npcs.reach {
            return false;
        }
        let (cx, cy) = ((p[0] / 1000.0).floor() as i32, (p[1] / 1000.0).floor() as i32);
        for dy in -1..2 {
            for dx in -1..2 {
                if !world.has(cx + dx, cy + dy) {
                    return false;
                }
            }
        }
        // (in a house that is shut up again it waits until that is open)
        !n.within || world.indoors(p[0], p[1], p[2] + 30.0)
    }

    fn npc_once(&mut self, world: &mut World, i: usize) {
        let mut n = std::mem::replace(&mut self.npcs.list[i], Npc::nobody());
        n.before = n.feet;
        if n.dead {
            n.down += STEP;
        }
        if n.air != Air::No {
            self.npc_air(world, &mut n);
        } else if n.dead {
            // (it lies)
        } else if self.npc_awake(world, &n) {
            n.age += STEP;
            n.said_t = (n.said_t - STEP).max(0.0);
            // (whoever drives it from outside chose among the places of the View it was shown: the last one)
            if let Driver::Outside = n.driver {
                n.goes(n.controls.sound().goal);
            }
            self.npc_senses(world, &mut n);
            let flees = self.npc_flees(world, &mut n);
            self.npc_way(world, &mut n);
            self.npc_view(world, &mut n);
            let (answer, outside) = match &mut n.driver {
                Driver::Script(s) => (s.think(&n.view), false),
                Driver::Own(f, state) => (f(&n.view, state), false),
                Driver::Outside => (n.controls, true),
            };
            let mut c = answer.sound();
            if flees {
                survive_collapse::run_on(&n, &mut c);
            }
            n.controls = c;
            if !outside && !flees {
                n.goes(c.goal);
            }
            if c.say != NOTHING && n.said_t <= 0.0 {
                n.said = c.say;
                n.said_t = 2.5;
                let p = n.place();
                self.event(EventKind::NpcSays, p[0], p[1], p[2], c.say as f64);
            }
            self.npc_moves(world, &mut n, &c);
            let p = n.place();
            n.within = world.indoors(p[0], p[1], p[2] + 30.0);
            self.npc_hands(world, &mut n, &c);
            self.npc_work(world, &mut n, &c);
            self.npc_needs(&mut n);
        }
        self.npcs.list[i] = n;
    }

    // A step on foot, as the Controls have it.
    fn npc_moves(&mut self, world: &World, n: &mut Npc, c: &Controls) {
        n.look = wrap_angle(n.look + c.turn);
        n.pitch = (n.pitch + c.tilt).max(-PITCH).min(PITCH);
        let busy = n.day.busy();
        if let Some(at) = n.day.before {
            // at work it faces what it works on, wherever its driver would look
            let p = n.place();
            let to = wrap_angle(atan2((p[0] - at[0]) as f32, (p[1] - at[1]) as f32) - n.look);
            n.look = wrap_angle(n.look + to.max(-AT_WORK).min(AT_WORK));
        }
        let (ahead, aside) = if busy { (0.0, 0.0) } else { (c.ahead, c.aside) };
        let moves = ahead * ahead + aside * aside > 0.01;
        n.sprints = c.sprint && !c.sneak && !c.aim && moves && ahead > 0.3 && n.needs.can_sprint();
        n.aims = c.aim && !n.sprints && !n.swims() && !n.climbs();
        let mut held = 0;
        if n.sprints {
            held |= feet::SPRINT;
        }
        if c.sneak {
            held |= feet::SNEAK;
        }
        if n.aims || c.fire || n.hands.shot < 1.0 || n.day.before.is_some() {
            held |= feet::FACE;
        }
        let press = Press { ahead: if moves { byte(ahead) } else { 128 }, aside: if moves { byte(aside) } else { 128 }, held: held, yaw: feet::turn_of(n.look), pitch: 16384 };
        if let Some(body) = self.npcs.body.as_mut() {
            // (one body for everybody: its pace on a felled tree is this one's)
            let p = n.feet.place();
            body.log_pace = world.logs.pace(world, p[0], p[1], p[2]) as f32;
            walker::walk_so(world, body, &mut n.feet, &press, n.strolls, &mut self.npcs.near);
        }
        n.crouch += ((if c.sneak { 1.0 } else { 0.0 }) - n.crouch).max(-CROUCH * STEP).min(CROUCH * STEP);
        if n.speed() > 60.0 {
            let p = n.place();
            let was = n.before.place();
            let to = wrap_angle(atan2((was[0] - p[0]) as f32, (was[1] - p[1]) as f32) - n.course);
            n.course = wrap_angle(n.course + to.max(-VEERS).min(VEERS));
        }
        self.npc_apart(world, n);
        // its steps are heard
        n.step_t -= STEP;
        if moves && n.speed() > 5.0 && n.step_t <= 0.0 {
            let p = n.place();
            let far = if n.swims() { senses::NOISE_SWIMMING } else { senses::footstep_radius(c.sneak, n.sprints) };
            self.foes.noise(p[0], p[1], p[2], far);
            n.step_t = senses::STEP_EVERY;
        }
    }

    // Two do not stand in one place: this one makes way.
    fn npc_apart(&mut self, world: &World, n: &mut Npc) {
        let p = n.place();
        let (mut x, mut y) = (p[0], p[1]);
        for o in self.npcs.people.iter() {
            if o.who == n.id || (o.at[2] - p[2]).abs() > 40.0 {
                continue;
            }
            let (dx, dy) = (x - o.at[0], y - o.at[1]);
            let d = (dx * dx + dy * dy).sqrt();
            if d < ROOM_BETWEEN {
                let push = (ROOM_BETWEEN - d) * 0.3;
                // (exactly on top of each other: each its own way)
                let (ux, uy) = if d > 0.01 { (dx / d, dy / d) } else if n.id > o.who { (1.0, 0.0) } else { (-1.0, 0.0) };
                x += ux * push;
                y += uy * push;
            }
        }
        if x != p[0] || y != p[1] {
            world.collide_circle(&mut x, &mut y, crate::character::BODY_RADIUS, p[2], &mut self.npcs.near);
            n.feet.x = x.to_bits();
            n.feet.y = y.to_bits();
        }
    }

    // Hunger, wounds and the circle, as for the player.
    pub(crate) fn npc_needs(&mut self, n: &mut Npc) {
        let e = Exertion { sprinting: n.sprints, moving: n.speed() > 1.0 };
        if n.swims() {
            n.needs.swim(STEP, n.sprints);
        }
        n.needs.tick(STEP, e);
        if let Some(z) = self.npcs.zone {
            let p = n.place();
            let (dx, dy) = (p[0] - z.x, p[1] - z.y);
            // (a round does not take the last one left, once the player's is over: royale.rs)
            let spared = self.round.as_ref().map_or(false, |r| r.done.is_some()) && self.npcs.alive() == 0;
            if dx * dx + dy * dy > z.radius * z.radius && !n.needs.dead() && !spared && n.air == Air::No {
                n.needs.health = (n.needs.health - z.hurts * STEP).max(0.0);
            }
        }
        if n.needs.dead() && !n.dead {
            if n.needs.end == End::Alive {
                n.needs.end = End::Killed;
            }
            // (who bleeds to death was killed by whoever gave it the wound)
            let by = if n.needs.end == End::Bleeding && n.age - n.hurt_by.1 < BLEED_CLOT * 3.0 { n.hurt_by.0 } else { 0 };
            self.npc_dies(n, by);
        }
    }

    // It falls where it stands. `by`: PLAYER, another's number, or 0.
    pub(crate) fn npc_dies(&mut self, n: &mut Npc, by: u32) {
        if n.dead {
            return;
        }
        n.dead = true;
        n.down = 0.0;
        n.killer = by;
        n.aims = false;
        n.sprints = false;
        n.said_t = 0.0;
        self.npcs.fallen += 1;
        if by == PLAYER {
            self.npcs.slain += 1;
        }
        let p = n.place();
        self.event(EventKind::NpcDied, p[0], p[1], p[2], n.id as f64);
        self.npc_leaves(n);
    }
}
