// npcio - what the driver of an NPC is told (View) and what it answers (Controls): docs/design/npcs.md. The scripted driver (npcmind.rs), a test and a
// model all stand between these two and get nothing else. A View holds only what this NPC has seen, heard or been told; Controls are what a
// player's hands could do. Both can be had as a row of numbers (Row), which is what a model reads and writes and what is recorded for training one.
//
// Angles are radians as seen from the NPC: a bearing is how far it would have to turn to face something, to the left positive (as a figure's yaw), a
// rise how far up from level it is. Distances are game units, over the ground.

use fang::math::{cos, sin, PI};

use crate::npc::{Nature, Role};

pub const VERSION: u32 = 2; // goes up when a field of either comes, goes or changes its meaning: a model is trained for one version

pub const KNOWN: usize = 6; // others it knows of, the most dangerous first
pub const NOISES: usize = 3; // the last ones first
pub const PLACES: usize = 8; // the best first
pub const WAYS: usize = 16; // directions, the first ahead, and on to the left

// Contact::what
pub const NOBODY: u8 = 0;
pub const PERSON: u8 = 1;
pub const ZOMBIE: u8 = 2;

// Contact::side
pub const FRIEND: u8 = 0;
pub const STRANGER: u8 = 1;
pub const FOE: u8 = 2;

// Contact::holds
pub const BARE: u8 = 0; // or cannot be told
pub const BLADE: u8 = 1;
pub const GUN: u8 = 2;

pub const LONG_AGO: f32 = 1.0e6; // seconds: never

#[derive(Clone, Copy, PartialEq)]
pub struct Contact {
    pub what: u8,
    pub side: u8,
    pub id: u32,       // the same for as long as it is known. A zombie and a person may have the same number
    pub bearing: f32,  // from the NPC's chest to the other's
    pub rise: f32,
    pub distance: f32,
    pub across: f32,   // its speed as judged, units a second: to the left as seen from here,
    pub towards: f32,  // and nearer
    pub age: f32,      // seconds since it was last seen; 0: it is in sight, else all this is where it was then
    pub sure: f32,     // 0..1: under 1 there is something, but not who
    pub stature: f32,  // how high it stands: 1 upright, less sneaking or lying (npc::stature)
    pub open: f32,     // how much of it is in sight: 1 all, under a half only its head
    pub holds: u8,
    pub aims: bool,    // its gun is laid on this one
}

impl Contact {
    pub fn none() -> Contact {
        Contact { what: NOBODY, side: STRANGER, id: 0, bearing: 0.0, rise: 0.0, distance: 0.0, across: 0.0, towards: 0.0, age: 0.0, sure: 0.0, stature: 1.0, open: 0.0, holds: BARE, aims: false }
    }

    pub fn is(&self) -> bool {
        self.what != NOBODY
    }

    pub fn seen(&self) -> bool {
        self.what != NOBODY && self.age <= 0.0
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Noise {
    pub loud: f32, // how far it carries, units; 0: there is none
    pub bearing: f32,
    pub distance: f32, // as judged by ear
    pub age: f32,
}

impl Noise {
    pub fn none() -> Noise {
        Noise { loud: 0.0, bearing: 0.0, distance: 0.0, age: LONG_AGO }
    }
}

// Place::what
pub const NOWHERE: u8 = 0;
pub const COVER: u8 = 1; // something to stand behind that the worst foe does not see through
pub const THING: u8 = 2; // to take
pub const BODY: u8 = 3; // to search
pub const HOUSE: u8 = 4; // not yet looked through
pub const OPENING: u8 = 5; // a window or door to board up
pub const POST: u8 = 6; // to watch from, or simply to go to
pub const LEADER: u8 = 7; // where one stands in the band
pub const LAST_SEEN: u8 = 8; // where a foe was last known, or a noise was
pub const AWAY: u8 = 9; // away from who is after it
pub const ZONE: u8 = 10; // inside of the circle
pub const KINDS: usize = 11;

#[derive(Clone, Copy, PartialEq)]
pub struct Place {
    pub what: u8,
    pub id: u32, // the same for the same place, for as long as it is offered
    pub bearing: f32,
    pub distance: f32,
    pub worth: f32, // 0..1: how much good it would do
    pub side: i8,   // cover: the side to look round, 1 left, -1 right, 0 over the top
}

impl Place {
    pub fn none() -> Place {
        Place { what: NOWHERE, id: 0, bearing: 0.0, distance: 0.0, worth: 0.0, side: 0 }
    }
}

// The NPC itself.
#[derive(Clone, Copy)]
pub struct Me {
    pub role: Role,
    pub nature: Nature,
    pub level: f32, // 0 a rookie .. 1 elite
    pub health: f32, // 0..100, and the next three
    pub stamina: f32,
    pub food: f32,
    pub water: f32,
    pub bleeding: u8, // wounds
    pub winded: bool, // cannot run
    pub speed: f32,
    pub sneaking: bool,
    pub pitch: f32,   // how far up it looks
    pub indoors: bool,
    pub swimming: bool,
    pub bandages: u8,
    pub meals: u8, // things it could eat or drink now with some good
}

// What is in its hands, and what else it could take in them.
#[derive(Clone, Copy)]
pub struct Arm {
    pub weapon: u8, // weapon::*
    pub gun: bool,
    pub loaded: u16,
    pub magazine: u16,
    pub spare: u16,  // rounds for it in the bag
    pub reload: f32, // seconds until it is loaded; 0: it is not being loaded
    pub wait: f32,   // seconds until it can shoot or strike again
    pub shot: f32,   // seconds since its own last shot; LONG_AGO: never
    pub cone: f32,   // radians: a round goes anywhere within this of where it points, as the NPC stands and holds it now
    pub has_gun: bool, // one with rounds for it
    pub has_blade: bool,
}

// How rounds go here.
#[derive(Clone, Copy)]
pub struct Air {
    pub flying: bool, // they take time, drop and drift (ballistics.rs); else they are there at once
    pub zero: f32,    // metres the sights are set to
    pub across: f32,  // the wind, units a second: to the left as it looks,
    pub along: f32,   // and away from it
}

// Where its last round went, once it could be seen.
#[derive(Clone, Copy)]
pub struct Fall {
    pub age: f32, // seconds since; LONG_AGO: none
    pub hit: bool,
    pub aside: f32, // radians it went by to the left of its mark,
    pub over: f32,  // and above it
}

// The way to the place it goes to, round what stands about and through doors.
#[derive(Clone, Copy)]
pub struct Way {
    pub on: bool, // there is a place it goes to, and a way
    pub there: bool, // it has got there
    pub what: u8,    // Place::what
    pub id: u32,
    pub bearing: f32, // to the next point of the way,
    pub distance: f32,
    pub left: f32, // and how far it still is altogether
}

#[derive(Clone, Copy)]
pub struct Band {
    pub size: u8, // alive, itself too; 1: alone
    pub fallen: u8,
    pub number: u8, // its own in the band; 0 leads
    pub near: u8,   // of them within 30 m
    pub engaged: bool, // one of them is in a fight
    pub bearing: f32,  // to the leader
    pub distance: f32,
}

// The circle of a round of last one standing.
#[derive(Clone, Copy)]
pub struct Zone {
    pub on: bool,
    pub outside: bool,
    pub bearing: f32,  // to its middle
    pub distance: f32,
    pub radius: f32,
    pub shrinks: f32, // units a second
    pub next_outside: bool, // outside the next circle
    pub next_left: f32,     // seconds until the current circle begins to close; 0 while closing, LONG_AGO when !on
}

#[derive(Clone)]
pub struct View {
    pub time: f64, // seconds of its life
    pub dt: f32,   // of this step
    pub me: Me,
    pub arm: Arm,
    pub air: Air,
    pub fall: Fall,
    pub light: f32,     // 1 by day .. 0 pitch dark
    pub gunfire: f32,   // how much farther shots carry to zombies (Mode::gunfire)
    pub struck: f32,    // seconds since it was last hurt,
    pub struck_from: f32, // the bearing of who did it,
    pub passed: f32,    // seconds since a round last went close by,
    pub passed_from: f32, // and the bearing it came from
    pub known: [Contact; KNOWN],
    pub noises: [Noise; NOISES],
    pub places: [Place; PLACES],
    pub way: Way,
    pub room: [f32; WAYS], // how far it could walk that way, units, up to ROOM
    pub band: Band,
    pub zone: Zone,
}

pub const ROOM: f32 = 300.0;

impl View {
    pub fn new(role: Role, nature: Nature) -> View {
        View {
            time: 0.0,
            dt: 0.0,
            me: Me { role: role, nature: nature, level: 0.0, health: 100.0, stamina: 100.0, food: 100.0, water: 100.0, bleeding: 0, winded: false, speed: 0.0, sneaking: false, pitch: 0.0, indoors: false, swimming: false, bandages: 0, meals: 0 },
            arm: Arm { weapon: 0, gun: false, loaded: 0, magazine: 0, spare: 0, reload: 0.0, wait: 0.0, shot: LONG_AGO, cone: 0.0, has_gun: false, has_blade: false },
            air: Air { flying: false, zero: 50.0, across: 0.0, along: 0.0 },
            fall: Fall { age: LONG_AGO, hit: false, aside: 0.0, over: 0.0 },
            light: 1.0,
            gunfire: 1.0,
            struck: LONG_AGO,
            struck_from: 0.0,
            passed: LONG_AGO,
            passed_from: 0.0,
            known: [Contact::none(); KNOWN],
            noises: [Noise::none(); NOISES],
            places: [Place::none(); PLACES],
            way: Way { on: false, there: false, what: NOWHERE, id: 0, bearing: 0.0, distance: 0.0, left: 0.0 },
            room: [ROOM; WAYS],
            band: Band { size: 1, fallen: 0, number: 0, near: 0, engaged: false, bearing: 0.0, distance: 0.0 },
            zone: Zone { on: false, outside: false, bearing: 0.0, distance: 0.0, radius: 0.0, shrinks: 0.0, next_outside: false, next_left: LONG_AGO },
        }
    }
}

// ---- the answer ------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub enum Hand {
    Keep,
    Gun, // the best one it has rounds for
    Blade,
    Bandage, // and uses it
    Meal,    // eats or drinks something
}

pub const HANDS: [Hand; 5] = [Hand::Keep, Hand::Gun, Hand::Blade, Hand::Bandage, Hand::Meal];

// Controls::goal, beside the number of one of View::places
pub const GO_ON: u8 = 254; // to the place it was going to
pub const STAY: u8 = 255; // to none

// Controls::say: words over its head
pub const NOTHING: u8 = 0;
pub const WARN: u8 = 1; // that's near enough
pub const GREET: u8 = 2;
pub const CONTACT: u8 = 3; // to the band
pub const RELOADS: u8 = 4;
pub const FLEES: u8 = 5;
pub const WORDS: usize = 6;
pub const HURT: u8 = WORDS as u8; // what was that for? Not a driver's: the body says it when it is struck by somebody who was no foe

#[derive(Clone, Copy, PartialEq)]
pub struct Controls {
    pub ahead: f32, // -1 back .. 1, where it looks
    pub aside: f32, // -1 left .. 1 right
    pub turn: f32,  // radians to turn in this step, to the left positive (the body has its limit, TURN)
    pub tilt: f32,  // and to look up
    pub sprint: bool,
    pub sneak: bool,
    pub aim: bool, // the gun up to the eye
    pub fire: bool, // held: a gun that shoots once for one pull has to be let go of between, and a blade strikes
    pub reload: bool,
    pub act: bool, // takes, opens, searches, works at the place it has got to
    pub hand: Hand,
    pub goal: u8,
    pub say: u8,
}

pub const TURN: f32 = 0.3; // radians in a step of a 30th of a second: as fast as a figure turns

impl Controls {
    pub fn still() -> Controls {
        Controls { ahead: 0.0, aside: 0.0, turn: 0.0, tilt: 0.0, sprint: false, sneak: false, aim: false, fire: false, reload: false, act: false, hand: Hand::Keep, goal: GO_ON, say: NOTHING }
    }

    // Walks along `bearing` without turning there: `pace` 0..1.
    pub fn walk(&mut self, bearing: f32, pace: f32) {
        self.ahead = cos(bearing) * pace;
        self.aside = -sin(bearing) * pace;
    }

    // Whatever a driver answered, as what a body can take: numbers that are none are nothing.
    pub fn sound(&self) -> Controls {
        let mut c = *self;
        c.ahead = clean(c.ahead, 1.0);
        c.aside = clean(c.aside, 1.0);
        c.turn = clean(c.turn, TURN);
        c.tilt = clean(c.tilt, TURN);
        if c.goal as usize >= PLACES && c.goal != STAY {
            c.goal = GO_ON;
        }
        if c.say as usize >= WORDS {
            c.say = NOTHING;
        }
        c
    }
}

fn clean(v: f32, most: f32) -> f32 {
    if v.is_finite() { v.max(-most).min(most) } else { 0.0 }
}

// An angle within half a turn either way.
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

// ---- as rows of numbers ------------------------------------------------------------------------------------------------------------------------

// Writes a row, or the names of its columns.
pub struct Row {
    pub values: Vec<f32>,
    pub names: Vec<String>,
    naming: bool,
    group: String,
}

const FAR: f32 = 4000.0; // distances are shares of this,
const FAST: f32 = 300.0; // speeds of this,
const SOON: f32 = 10.0; // and seconds of this, none of them over 1

impl Row {
    pub fn new(naming: bool) -> Row {
        Row { values: Vec::new(), names: Vec::new(), naming: naming, group: String::new() }
    }

    fn part(&mut self, name: &str, k: usize) {
        if self.naming {
            self.group = format!("{}{}.", name, k);
        }
    }

    fn put(&mut self, name: &str, v: f32) {
        self.values.push(if v.is_finite() { v.max(-1.0).min(1.0) } else { 0.0 });
        if self.naming {
            self.names.push(format!("{}{}", self.group, name));
        }
    }

    fn yes(&mut self, name: &str, v: bool) {
        self.put(name, if v { 1.0 } else { 0.0 });
    }

    // One column for each of `n`, 1 in that of `v`.
    fn one(&mut self, name: &str, v: usize, n: usize) {
        for k in 0..n {
            self.values.push(if k == v { 1.0 } else { 0.0 });
            if self.naming {
                self.names.push(format!("{}{}_{}", self.group, name, k));
            }
        }
    }

    // A bearing, without a jump behind the back.
    fn way(&mut self, name: &str, bearing: f32) {
        self.put(&if self.naming { format!("{}_cos", name) } else { String::new() }, cos(bearing));
        self.put(&if self.naming { format!("{}_sin", name) } else { String::new() }, sin(bearing));
    }

    fn plain(&mut self) {
        self.group = String::new();
    }

    // The View, always in the same order and always as many numbers (view_columns).
    pub fn view(&mut self, v: &View) {
        self.values.clear();
        self.names.clear();
        self.plain();
        self.one("role", role_number(v.me.role), 4);
        self.one("nature", nature_number(v.me.nature), 3);
        self.put("level", v.me.level);
        self.put("health", v.me.health / 100.0);
        self.put("stamina", v.me.stamina / 100.0);
        self.put("food", v.me.food / 100.0);
        self.put("water", v.me.water / 100.0);
        self.put("bleeding", v.me.bleeding as f32 / 3.0);
        self.yes("winded", v.me.winded);
        self.put("speed", v.me.speed / FAST);
        self.yes("sneaking", v.me.sneaking);
        self.put("pitch", v.me.pitch);
        self.yes("indoors", v.me.indoors);
        self.yes("swimming", v.me.swimming);
        self.put("bandages", v.me.bandages as f32 / 4.0);
        self.put("meals", v.me.meals as f32 / 8.0);
        self.one("weapon", v.arm.weapon as usize, crate::weapon::COUNT);
        self.put("loaded", v.arm.loaded as f32 / v.arm.magazine.max(1) as f32);
        self.put("spare", v.arm.spare as f32 / 60.0);
        self.put("reload", v.arm.reload / 4.0);
        self.put("wait", v.arm.wait);
        self.put("shot", v.arm.shot / SOON);
        self.put("cone", v.arm.cone * 5.0);
        self.yes("has_gun", v.arm.has_gun);
        self.yes("has_blade", v.arm.has_blade);
        self.yes("flying", v.air.flying);
        self.put("zero", v.air.zero / 150.0);
        self.put("wind_across", v.air.across / FAST);
        self.put("wind_along", v.air.along / FAST);
        self.put("fall_age", v.fall.age / SOON);
        self.yes("fall_hit", v.fall.hit);
        self.put("fall_aside", v.fall.aside * 5.0);
        self.put("fall_over", v.fall.over * 5.0);
        self.put("light", v.light);
        self.put("gunfire", v.gunfire / 4.0);
        self.put("struck", v.struck / SOON);
        self.way("struck_from", v.struck_from);
        self.put("passed", v.passed / SOON);
        self.way("passed_from", v.passed_from);
        for k in 0..KNOWN {
            let c = v.known[k];
            self.part("known", k);
            self.one("what", c.what as usize, 3);
            self.one("side", c.side as usize, 3);
            self.way("bearing", c.bearing);
            // (small angles count when a gun is laid: they have a column that is not flattened by the cosine)
            self.put("near_bearing", c.bearing * 5.0);
            self.put("rise", c.rise * 2.0);
            self.put("distance", c.distance / FAR);
            self.put("across", c.across / FAST);
            self.put("towards", c.towards / FAST);
            self.put("age", c.age / SOON);
            self.put("sure", c.sure);
            self.put("stature", c.stature);
            self.put("open", c.open);
            self.one("holds", c.holds as usize, 3);
            self.yes("aims", c.aims);
        }
        for k in 0..NOISES {
            let n = v.noises[k];
            self.part("noise", k);
            self.put("loud", n.loud / FAR);
            self.way("bearing", n.bearing);
            self.put("distance", n.distance / FAR);
            self.put("age", n.age / SOON);
        }
        for k in 0..PLACES {
            let p = v.places[k];
            self.part("place", k);
            self.one("what", p.what as usize, KINDS);
            self.way("bearing", p.bearing);
            self.put("distance", p.distance / FAR);
            self.put("worth", p.worth);
            self.put("side", p.side as f32);
        }
        self.plain();
        self.yes("way_on", v.way.on);
        self.yes("way_there", v.way.there);
        self.one("way_what", v.way.what as usize, KINDS);
        self.way("way", v.way.bearing);
        self.put("way_distance", v.way.distance / ROOM);
        self.put("way_left", v.way.left / FAR);
        for k in 0..WAYS {
            self.part("room", k);
            self.put("free", v.room[k] / ROOM);
        }
        self.plain();
        self.put("band_size", v.band.size as f32 / 8.0);
        self.put("band_fallen", v.band.fallen as f32 / 8.0);
        self.put("band_number", v.band.number as f32 / 8.0);
        self.put("band_near", v.band.near as f32 / 8.0);
        self.yes("band_engaged", v.band.engaged);
        self.way("leader", v.band.bearing);
        self.put("leader_distance", v.band.distance / FAR);
        self.yes("zone_on", v.zone.on);
        self.yes("zone_outside", v.zone.outside);
        self.way("zone", v.zone.bearing);
        self.put("zone_distance", v.zone.distance / FAR);
        self.put("zone_radius", v.zone.radius / FAR);
        self.put("zone_shrinks", v.zone.shrinks / 100.0);
        self.yes("zone_next_outside", v.zone.next_outside);
        self.put("zone_next_left", v.zone.next_left / 120.0);
    }

    // Controls, in the order of `controls_from`.
    pub fn controls(&mut self, c: &Controls) {
        self.values.clear();
        self.names.clear();
        self.plain();
        self.put("ahead", c.ahead);
        self.put("aside", c.aside);
        self.put("turn", c.turn / TURN);
        self.put("tilt", c.tilt / TURN);
        self.yes("sprint", c.sprint);
        self.yes("sneak", c.sneak);
        self.yes("aim", c.aim);
        self.yes("fire", c.fire);
        self.yes("reload", c.reload);
        self.yes("act", c.act);
        self.one("hand", hand_number(c.hand), HANDS.len());
        let goal = if c.goal == STAY { PLACES + 1 } else if (c.goal as usize) < PLACES { c.goal as usize } else { PLACES };
        self.one("goal", goal, PLACES + 2);
        self.one("say", c.say as usize, WORDS);
    }
}

pub const ANSWER: usize = 10 + 5 + PLACES + 2 + WORDS; // numbers in a row of Controls

fn role_number(r: Role) -> usize {
    match r {
        Role::Scavenger => 0,
        Role::Builder => 1,
        Role::Bandit => 2,
        Role::Fighter => 3,
    }
}

fn nature_number(n: Nature) -> usize {
    match n {
        Nature::Friendly => 0,
        Nature::Wary => 1,
        Nature::Hostile => 2,
    }
}

fn hand_number(h: Hand) -> usize {
    match h {
        Hand::Keep => 0,
        Hand::Gun => 1,
        Hand::Blade => 2,
        Hand::Bandage => 3,
        Hand::Meal => 4,
    }
}

// How many numbers a row of a View has.
pub fn view_columns() -> usize {
    let mut r = Row::new(false);
    r.view(&View::new(Role::Fighter, Nature::Hostile));
    r.values.len()
}

// What a model's row of ANSWER numbers means: a button is down over a half, and of a group the largest is taken.
pub fn controls_from(row: &[f32]) -> Controls {
    let mut c = Controls::still();
    if row.len() < ANSWER {
        return c;
    }
    c.ahead = row[0];
    c.aside = row[1];
    c.turn = row[2] * TURN;
    c.tilt = row[3] * TURN;
    c.sprint = row[4] > 0.5;
    c.sneak = row[5] > 0.5;
    c.aim = row[6] > 0.5;
    c.fire = row[7] > 0.5;
    c.reload = row[8] > 0.5;
    c.act = row[9] > 0.5;
    c.hand = HANDS[largest(row, 10, HANDS.len())];
    let goal = largest(row, 15, PLACES + 2);
    c.goal = if goal < PLACES { goal as u8 } else if goal == PLACES { GO_ON } else { STAY };
    c.say = largest(row, 15 + PLACES + 2, WORDS) as u8;
    c.sound()
}

fn largest(row: &[f32], from: usize, n: usize) -> usize {
    let mut best = 0;
    for k in 1..n {
        if row[from + k] > row[from + best] {
            best = k;
        }
    }
    best
}
