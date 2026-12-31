// squad - Squad (docs/design/squad.md): four hired hands against those who hold the island's walled base, in turns. The numbers are survival's squad.rs, the squares squadgrid.rs,
// what the others (and the four, when they play by themselves) decide squadplan.rs, the pointer, the keys and the camera squadview.rs. Here: who is there, who sees whom, what
// one of them is doing, and whose turn it is.
//
// All of them are NPCs (survive_npcs.rs) that nobody drives but this: a body with a weapon, blood, a voice and a fall of its own. The world does not stand still between two
// orders; whoever has none just stands there. One throw of the dice decides a round before it leaves (squad::chance) and it is then laid so that it goes there: into what is seen
// of the target, or past it, where it flies on and strikes what is there. So walls, cars and friends in the way count without a rule of their own.

use fang::math::{atan2, cos, sin};
use fang::rng::Rng;
use survival::blast;
use survival::fit::Fitted;
use survival::item;
use survival::mode;
use survival::npc::{self, Level, Nature, Role};
use survival::npcio::{wrap, Controls, NOTHING};
use survival::squad::{self as rules, Fighter, Say, METRE};
use survival::weapon;
use worldgen::outposts::BASE;

use crate::character::BODY_RADIUS;
use crate::digest::Mix;
use crate::game::Game;
use crate::obstacle::Obstacle;
use crate::people::{self, Outfit};
use crate::squadgrid::{long, Field, Grid};
use crate::squadkit::Packed;
use crate::squadplan::Order;
use crate::squadview::{Hover, View};
use crate::survive::{EventKind, Survival, BY_ANOTHER};
use crate::survive_npchands::Lay;
use crate::survive_npcs::{Driver, Newcomer};
use crate::world::World;

pub const HALF: f64 = 1800.0; // game units: the ground reaches so far from the middle of the base
pub const EYES: f64 = 52.0; // of who stands: from there one sees, and shoots
const LOOKS: f64 = 0.12; // seconds between two looks round
const HOUR: f64 = 10.0;
const EXIT: f64 = 190.0; // the way home: so near it one is there
const FOLLOWS: usize = 6; // orders one of them thinks of in a turn, at most
const NUMBERS: f64 = 1.6; // seconds a number stands over somebody
const SAID: f64 = 2.6;

// What is seen of somebody: beside the middle, over the feet of one who stands, and how much of him that is.
const PARTS: [(f64, f64, f64); 5] = [(0.0, 41.0, 0.35), (0.0, 54.0, 0.2), (-9.0, 36.0, 0.15), (9.0, 36.0, 0.15), (0.0, 15.0, 0.15)];

#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
    Brief,      // what it is about, before all else
    Free,       // nobody of the others is in sight: all walk as they like
    Ours,       // our turn,
    Theirs,     // theirs,
    Stopped,    // and one of theirs has come into the sight of somebody who has points left
    Over(bool), // won?
}

pub enum Act {
    Walk { way: Vec<[f64; 3]>, k: usize, stuck: f64, turned: i32, near: f64, then: Option<usize> }, // then: that one is cut loose, or bandaged
    Shoot { at: usize, rounds: u8, nth: u8, aims: i32, t: f64, out: bool },
    Throw { to: [f64; 3], t: f64, thrown: bool },
    Reload { t: f64 },
    Mend { whom: usize, t: f64 },
    Loose { whom: usize, t: f64 },
}

pub struct Unit {
    pub id: u32, // among the NPCs
    pub ours: bool,
    pub who: usize, // in squad::SQUAD, or FOES
    pub f: Fighter,
    pub look: Outfit,
    pub first: Outfit, // how it looked before anything of its clothes was changed
    pub fitted: Fitted, // to each kind of gun it may take in hand (squadkit.rs),
    pub parts: rules::Parts, // and to the one it has
    pub guard: f64, // so much of a wound comes through what it wears
    pub bound: bool, // still to be cut loose
    pub at: [f64; 3],
    pub hp: f64,
    pub alive: bool,
    pub ap: i32,
    pub low: bool,
    pub aims: i32, // as the player has set it
    pub burst: bool,
    pub weapon: u8,
    pub loaded: u16,
    pub spare: u32,
    pub grenades: u8,
    pub bandages: u8,
    pub bleeds: bool,
    pub seer: Option<usize>, // one of theirs: the nearest of ours who sees him now
    pub seen: bool, // by the other side, now;
    pub last: Option<[f64; 3]>, // and where it was when it was seen last
    pub alert: bool, // it knows that somebody is there,
    pub knows: Option<[f64; 3]>, // and about where
    pub notices: f64,
    pub home: [f64; 3],
    pub hold: f64, // it goes no farther from there; 0: anywhere
    pub route: Vec<[f64; 3]>,
    pub leg: usize,
    pub pause: f64,
    pub act: Option<Act>,
    pub moved: bool,  // in this turn
    pub thought: usize,
    pub reacted: bool,
    pub said: String,
    pub said_for: f64,
    pub kills: u32,
}

pub struct Number {
    pub at: [f64; 3],
    pub text: String,
    pub bad: bool,
    pub age: f64,
}

pub struct Squad {
    pub site: [f64; 3],
    pub grid: Grid,
    pub exit: [f64; 3],
    pub units: Vec<Unit>,
    pub phase: Phase,
    pub round: u32,
    pub rounds: u32, // of the whole mission
    quiet: u32,
    pub turn: usize, // of theirs: whose
    pub first: Option<usize>, // who shoots into somebody else's move
    pub chosen: usize,
    pub auto: bool, // the four play by themselves
    pub roofs: bool, // all roofs off
    pub throwing: bool,
    pub view: View,
    pub hover: Hover,
    pub field: Option<Field>, // of the chosen one, as far as its points go
    pub(crate) field_of: (usize, i32, [i64; 2]),
    pub numbers: Vec<Number>,
    pub told: String,
    pub told_for: f64,
    pub bad: bool,
    pub t: f64,
    pub took: f64, // seconds since the briefing
    pub(crate) wait: f64, // seconds until the next of theirs does something
    looks: f64,
    renew: bool, // the ground is to be looked over again
    pub(crate) stood: bool, // and has been, since the last car was set down
    pub(crate) held: (u64, u8),
    pub kit: Option<usize>, // before they go: whose bag is open,
    pub(crate) wants: Option<Option<usize>>, // whose is to be,
    pub(crate) grabs: bool, // E: all that is in the truck,
    pub(crate) packed: Packed, // and what they had with them the last time
    pub(crate) dt: f64,
    pub(crate) dice: Rng,
    pub(crate) near: Vec<Obstacle>,
    runs: u32,
    was: worldgen::edits::Edits,
}

pub fn flat(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
}

fn yaw_to(a: [f64; 3], b: [f64; 3]) -> f32 {
    atan2((a[0] - b[0]) as f32, (a[1] - b[1]) as f32)
}

pub fn eyes(at: [f64; 3], low: bool) -> [f64; 3] {
    [at[0], at[1], at[2] + EYES * npc::stature(if low { 1.0 } else { 0.0 }, 0.0)]
}

fn clear(world: &World, a: [f64; 3], b: [f64; 3], near: &mut Vec<Obstacle>) -> bool {
    if world.sight_blocked(a, b, near).is_some() {
        return false;
    }
    // (the ground, which that does not know)
    for k in 1..8 {
        let t = k as f64 / 8.0;
        if world.in_earth(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t) {
            return false;
        }
    }
    true
}

// The share of somebody at `feet` that is seen from `eye`, and the best of what is seen to aim at.
pub fn exposed(world: &World, eye: [f64; 3], feet: [f64; 3], low: bool, near: &mut Vec<Obstacle>) -> (f64, Option<[f64; 3]>) {
    let up = npc::stature(if low { 1.0 } else { 0.0 }, 0.0);
    let far = flat(eye, feet).max(1.0);
    let (sx, sy) = (-(feet[1] - eye[1]) / far, (feet[0] - eye[0]) / far);
    let mut share = 0.0;
    let mut best: Option<[f64; 3]> = None;
    for p in PARTS.iter() {
        let at = [feet[0] + sx * p.0, feet[1] + sy * p.0, feet[2] + p.1 * up];
        if clear(world, eye, at, near) {
            share += p.2;
            if best.is_none() {
                best = Some(at);
            }
        }
    }
    (share, best)
}

// Is anything of him seen? (The chest, or the head.)
pub fn sees(world: &World, eye: [f64; 3], feet: [f64; 3], low: bool, near: &mut Vec<Obstacle>) -> bool {
    let up = npc::stature(if low { 1.0 } else { 0.0 }, 0.0);
    PARTS[0..2].iter().any(|p| clear(world, eye, [feet[0], feet[1], feet[2] + p.1 * up], near))
}

// Hair, beard and the rest of the five; the others wear the major's dark green.
fn looks_of(ours: bool, who: usize, n: u32) -> Outfit {
    let mut o = Outfit::random(0x51ed_270b ^ n.wrapping_mul(0x9e37_79b1));
    o.vest = people::VEST_NONE;
    o.pack = people::PACK_NONE;
    if !ours {
        o.body = people::BODY_MAN;
        o.top = if who == rules::MAJOR { people::TOP_COAT } else { people::TOP_JACKET };
        o.top_color = if who == rules::MAJOR { 7 } else { 4 }; // burgundy; charcoal
        o.pants = people::PANTS_BLACK;
        o.hat = if who == rules::MAJOR { people::HAT_CAP } else if who == rules::SHARP { people::HAT_BOONIE } else if who == rules::GUNNER { people::HAT_HELMET } else { people::HAT_BEANIE };
        o.vest = if who == rules::GUNNER { people::VEST_ON } else { people::VEST_NONE };
        return o.clamped();
    }
    let (body, top, color, pants, hat, hair, hair_color, beard, pack) = match who {
        rules::BRICK => (people::BODY_MAN, people::TOP_VEST, 2, people::PANTS_CARGO, people::HAT_NONE, people::HAIR_BALD, 1, people::BEARD_FULL, people::PACK_FIELD),
        rules::MAGPIE => (people::BODY_WOMAN, people::TOP_HOODIE, 0, people::PANTS_BLACK, people::HAT_BANDANA, people::HAIR_CREST, 1, people::BEARD_NONE, people::PACK_DAYPACK),
        rules::DEACON => (people::BODY_MAN, people::TOP_COAT, 5, people::PANTS_BROWN, people::HAT_BOONIE, people::HAIR_LONG, 4, people::BEARD_SHORT, people::PACK_NONE),
        rules::STITCH => (people::BODY_WOMAN, people::TOP_JACKET, 3, people::PANTS_KHAKI, people::HAT_NONE, people::HAIR_PONYTAIL, 3, people::BEARD_NONE, people::PACK_HIKING),
        _ => (people::BODY_MAN, people::TOP_FLANNEL, 6, people::PANTS_GREY, people::HAT_NONE, people::HAIR_SHORT, 0, people::BEARD_STUBBLE, people::PACK_NONE),
    };
    o.body = body;
    o.top = top;
    o.top_color = color;
    o.pants = pants;
    o.hat = hat;
    o.hair = hair;
    o.hair_color = hair_color;
    o.beard = beard;
    o.pack = pack;
    if who == rules::BRICK {
        o.vest = people::VEST_ON;
    }
    o.clamped()
}

impl Unit {
    pub fn eye(&self) -> [f64; 3] {
        eyes(self.at, self.low)
    }

    pub fn fights(&self) -> bool {
        self.alive && self.f.gun.is_some()
    }

    pub fn metres(&self, to: [f64; 3]) -> f64 {
        flat(self.at, to) / METRE
    }
}

impl Squad {
    pub fn say(&mut self, i: usize, what: Say) {
        if i < self.units.len() && self.units[i].alive && self.units[i].ours {
            let words = rules::says(self.units[i].who, what, self.dice.next_u32() >> 8);
            self.units[i].said = words.to_string();
            self.units[i].said_for = SAID;
        }
    }

    fn shout(&mut self, i: usize, alarm: bool) {
        let words = rules::shouts(alarm, self.dice.next_u32() >> 8);
        self.units[i].said = words.to_string();
        self.units[i].said_for = SAID;
    }

    pub fn tell(&mut self, bad: bool, text: &str) {
        self.told = text.to_string();
        self.told_for = 3.5;
        self.bad = bad;
    }

    pub fn captive(&self) -> Option<usize> {
        self.units.iter().position(|u| u.ours && u.who == rules::CAPTIVE)
    }

    pub fn in_turns(&self) -> bool {
        self.phase == Phase::Ours || self.phase == Phase::Theirs || self.phase == Phase::Stopped
    }

    pub fn over(&self) -> bool {
        matches!(self.phase, Phase::Over(_))
    }

    pub fn left(&self, ours: bool) -> usize {
        self.units.iter().filter(|u| u.alive && u.ours == ours && (!ours || u.who != rules::CAPTIVE)).count()
    }

    // Can the player give orders to this one now?
    pub fn orders(&self, i: usize) -> bool {
        let u = &self.units[i];
        u.alive && u.ours && !u.bound && match self.phase {
            Phase::Free => true,
            Phase::Ours => !self.busy(),
            Phase::Stopped => !self.units.iter().any(|u| u.ours && u.act.is_some()),
            _ => false,
        }
    }

    // Somebody is at something.
    pub fn busy(&self) -> bool {
        self.units.iter().any(|u| u.act.is_some()) || self.wait > 0.0
    }

    // Where all the living stand but this one: nobody walks through them.
    pub fn others(&self, i: usize) -> Vec<[f64; 3]> {
        let mine = self.units[i].ours;
        // (who is not seen is found out by running into him)
        self.units.iter().enumerate().filter(|(k, u)| *k != i && u.alive && (u.ours == mine || u.seen)).map(|(_k, u)| u.at).collect()
    }

    pub fn field_from(&self, i: usize, most: f64) -> Option<Field> {
        let at = self.units[i].at;
        let from = match self.grid.at(at[0], at[1]) {
            Some(c) if self.grid.free[c] => c,
            _ => self.grid.nearest(at[0], at[1], 3, &[])?,
        };
        Some(self.grid.field(from, most, &self.others(i)))
    }

    // How many units one can walk with so many points.
    pub fn reach(&self, i: usize, points: i32) -> f64 {
        (points.max(0) as f64 + 0.04) * METRE / if self.units[i].low { rules::LOW_PACE } else { 1.0 }
    }

    fn pays(&mut self, i: usize, points: i32) -> bool {
        if !self.in_turns() {
            return true;
        }
        if self.units[i].ap < points {
            return false;
        }
        self.units[i].ap = self.units[i].ap.saturating_sub(points);
        true
    }

    // The chance of a shot by `i` at `j` as they stand, and of each round of a burst. 0: nothing of him is to be seen.
    pub fn odds(&mut self, world: &World, i: usize, j: usize, aims: i32, nth: u8) -> f64 {
        let (eye, at, low) = (self.units[i].eye(), self.units[j].at, self.units[j].low);
        if self.friend_before(i, eye, at).is_some() {
            return 0.0;
        }
        let share = exposed(world, eye, at, low, &mut self.near).0;
        let u = &self.units[i];
        rules::chance(u.f.aim, u.weapon, &u.parts, u.metres(at), aims, u.low, share, nth)
    }

    // Who of his own side is in his line of fire?
    pub fn friend_before(&self, i: usize, eye: [f64; 3], at: [f64; 3]) -> Option<usize> {
        let to = [at[0], at[1], at[2] + 38.0];
        let far = flat(eye, to).max(1.0);
        for (k, u) in self.units.iter().enumerate() {
            if k == i || !u.alive || u.ours != self.units[i].ours {
                continue;
            }
            let (dx, dy) = (u.at[0] - eye[0], u.at[1] - eye[1]);
            let along = (dx * (to[0] - eye[0]) + dy * (to[1] - eye[1])) / far;
            let aside = (dx * (to[1] - eye[1]) - dy * (to[0] - eye[0])).abs() / far;
            let z = eye[2] + (to[2] - eye[2]) * along / far;
            let top = u.at[2] + 64.0 * npc::stature(if u.low { 1.0 } else { 0.0 }, 0.0);
            if along > 8.0 && along < far - 10.0 && aside < npc::GIRTH + 5.0 && z < top + 2.0 && z > u.at[2] {
                return Some(k);
            }
        }
        None
    }

    // ---- orders. False: it cannot be done now.

    pub fn order(&mut self, world: &World, i: usize, o: Order) -> bool {
        match o {
            Order::Walk(to) => self.order_walk(i, to, None),
            Order::Shoot(j, aims, burst) => self.order_shoot(world, i, j, aims, burst),
            Order::Throw(to) => {
                if self.units[i].grenades == 0 || self.units[i].metres(to) > rules::THROWS || !self.pays(i, rules::THROW) {
                    return false;
                }
                self.units[i].grenades -= 1;
                self.units[i].act = Some(Act::Throw { to: to, t: 0.0, thrown: false });
                true
            }
            Order::Reload => {
                let u = &self.units[i];
                if u.spare == 0 || u.loaded >= weapon::def(u.weapon).magazine || !weapon::def(u.weapon).gun || !self.pays(i, rules::RELOAD) {
                    return false;
                }
                self.units[i].act = Some(Act::Reload { t: 0.0 });
                true
            }
            Order::Mend(j) => {
                if self.units[i].bandages == 0 || !self.units[j].alive || (self.units[j].hp >= self.units[j].f.health && !self.units[j].bleeds) {
                    return false;
                }
                if i != j && self.units[i].metres(self.units[j].at) > rules::CLOSE {
                    return self.beside(i, j);
                }
                if !self.pays(i, rules::BANDAGE) {
                    return false;
                }
                self.units[i].act = Some(Act::Mend { whom: j, t: 0.0 });
                true
            }
            Order::Loose(j) => {
                if !self.units[j].bound {
                    return false;
                }
                if self.units[i].metres(self.units[j].at) > rules::CLOSE {
                    return self.beside(i, j);
                }
                if !self.pays(i, rules::FREE) {
                    return false;
                }
                self.units[i].act = Some(Act::Loose { whom: j, t: 0.0 });
                true
            }
            Order::Low => {
                if !self.pays(i, rules::LOW) {
                    return false;
                }
                self.units[i].low = !self.units[i].low;
                self.field = None;
                true
            }
            Order::Done => false,
        }
    }

    // Up to that one, and then what is to be done there.
    fn beside(&mut self, i: usize, j: usize) -> bool {
        let at = self.units[j].at;
        let most = if self.in_turns() { self.reach(i, self.units[i].ap) } else { 1.0e6 };
        let f = match self.field_from(i, most) {
            Some(f) => f,
            None => return false,
        };
        let taken = self.others(i);
        let mut best: Option<(u32, usize)> = None;
        for c in 0..self.grid.free.len() {
            if f.reached(c) {
                let p = self.grid.place(c);
                let d = flat(p, at);
                if d < 1.4 * METRE && (p[2] - at[2]).abs() < 30.0 && !taken.iter().any(|t| flat(*t, p) < 22.0) && best.map_or(true, |b| f.cost[c] < b.0) {
                    best = Some((f.cost[c], c));
                }
            }
        }
        match best {
            Some((_far, c)) => self.order_walk(i, c, Some(j)),
            None => false,
        }
    }

    pub fn order_walk(&mut self, i: usize, to: usize, then: Option<usize>) -> bool {
        let most = if self.in_turns() { self.reach(i, self.units[i].ap) } else { 1.0e6 };
        let f = match self.field_from(i, most) {
            Some(f) => f,
            None => return false,
        };
        if !f.reached(to) || self.others(i).iter().any(|t| flat(*t, self.grid.place(to)) < 22.0) {
            return false;
        }
        let way = self.grid.way(&f, to);
        if way.is_empty() || !self.pays(i, rules::walk(long(self.units[i].at, &way) / METRE, self.units[i].low)) {
            return false;
        }
        self.units[i].act = Some(Act::Walk { way: way, k: 0, stuck: 0.0, turned: 0, near: 1.0e9, then: then });
        self.units[i].moved = true;
        true
    }

    fn order_shoot(&mut self, world: &World, i: usize, j: usize, aims: i32, burst: bool) -> bool {
        let (w, loaded) = (self.units[i].weapon, self.units[i].loaded);
        let burst = burst && rules::bursts(w);
        if !self.units[j].alive || loaded == 0 || !weapon::def(w).gun || self.odds(world, i, j, aims, 0) <= 0.0 || !self.pays(i, rules::shot(w, aims, burst)) {
            return false;
        }
        let rounds = if burst { (rules::ROUNDS as u16).min(loaded) as u8 } else { 1 };
        self.units[i].act = Some(Act::Shoot { at: j, rounds: rounds, nth: 0, aims: aims, t: 0.0, out: false });
        true
    }

    // It stops where it is, and has back what the rest of the way would have cost.
    fn halts(&mut self, i: usize) {
        let mut back = 0;
        if let Some(Act::Walk { way, k, .. }) = &self.units[i].act {
            back = (long(self.units[i].at, &way[(*k).min(way.len())..]) / METRE * if self.units[i].low { rules::LOW_PACE } else { 1.0 }).floor() as i32;
            self.units[i].act = None;
        }
        if self.in_turns() {
            self.units[i].ap = (self.units[i].ap + back).min(self.units[i].f.points());
        }
        self.field = None;
    }

    // ---- who sees whom

    fn alarm(&mut self, at: [f64; 3], far: f64) {
        for u in self.units.iter_mut() {
            if !u.ours && u.alive && flat(u.at, at) < far * METRE {
                if !u.alert || u.knows.is_none() {
                    u.knows = Some(at);
                }
                u.alert = true;
            }
        }
    }

    fn look_round(&mut self, world: &World, s: &Survival) {
        let n = self.units.len();
        let mut near = std::mem::replace(&mut self.near, Vec::new());
        let mut seen: Vec<Option<usize>> = vec![None; n];
        let mut spotted: Vec<(usize, usize)> = Vec::new(); // who of theirs sees whom of ours
        for e in 0..n {
            if self.units[e].ours || !self.units[e].alive {
                continue;
            }
            for m in 0..n {
                let (a, b) = (&self.units[e], &self.units[m]);
                if !b.ours || !b.alive || b.bound {
                    continue;
                }
                let far = b.metres(a.at);
                if far > rules::SEES {
                    continue;
                }
                let nearer = seen[e].map_or(true, |k| far < self.units[k].metres(a.at));
                if nearer && b.who != rules::CAPTIVE && far <= if a.low { rules::SEES_LOW } else { rules::SEES } && sees(world, b.eye(), a.at, a.low, &mut near) {
                    seen[e] = Some(m);
                }
                if far <= if b.low { rules::SEES_LOW } else { rules::SEES } {
                    let look = s.npcs.at(a.id).map_or(0.0, |k| s.npcs.list[k].look);
                    let aside = wrap(yaw_to(a.at, b.at) - look).abs();
                    // (who suspects nothing sees what is before him, and what comes close)
                    if (a.alert || aside < 1.1 || far < 3.0) && sees(world, a.eye(), b.at, b.low, &mut near) {
                        spotted.push((e, m));
                    }
                }
            }
        }
        self.near = near;
        for e in 0..n {
            if self.units[e].ours {
                self.units[e].seen = spotted.iter().any(|p| p.1 == e);
                if self.units[e].seen {
                    self.units[e].last = Some(self.units[e].at);
                }
            }
        }
        let mut fresh = false;
        for e in 0..n {
            if self.units[e].ours {
                continue;
            }
            let was = self.units[e].seen;
            self.units[e].seer = seen[e];
            self.units[e].seen = seen[e].is_some() && self.units[e].alive;
            if self.units[e].seen {
                self.units[e].last = Some(self.units[e].at);
            }
            if self.units[e].seen && !was {
                fresh = true;
                self.sighted(e);
            }
            let whom = spotted.iter().filter(|p| p.0 == e).map(|p| p.1).min_by(|a, b| self.units[e].metres(self.units[*a].at).total_cmp(&self.units[e].metres(self.units[*b].at)));
            match whom {
                Some(m) => {
                    let at = self.units[m].at;
                    // (it takes a moment to understand what one sees; in turns that is over when the turn is)
                    self.units[e].notices += LOOKS * if self.units[e].metres(at) < 15.0 { 2.5 } else { 1.0 };
                    self.units[e].knows = Some(at);
                    if !self.units[e].alert && self.units[e].notices > 0.7 {
                        self.units[e].alert = true;
                        self.shout(e, true);
                        self.alarm(at, 20.0);
                    }
                }
                None => self.units[e].notices = (self.units[e].notices - 0.5 * LOOKS).max(0.0),
            }
        }
        let known = spotted.iter().any(|p| self.units[p.0].alert);
        if self.phase == Phase::Free && (fresh || known) {
            self.contact(known && !fresh);
        }
        // somebody of ours who walks into somebody's sight stops
        if fresh && self.phase == Phase::Ours {
            for i in 0..n {
                if self.units[i].ours && matches!(self.units[i].act, Some(Act::Walk { .. })) {
                    self.halts(i);
                }
            }
        }
    }

    // Who sees it says so, and with the first one it is their move.
    fn sighted(&mut self, e: usize) {
        if let Some(i) = self.units[e].seer {
            if self.units[i].said_for <= 0.0 {
                self.say(i, Say::Contact);
            }
            if self.phase == Phase::Free {
                self.choose(i);
            }
        }
    }

    fn contact(&mut self, surprised: bool) {
        for i in 0..self.units.len() {
            self.halts(i);
            self.units[i].act = None;
            self.units[i].reacted = false;
        }
        self.round = 1;
        self.rounds += 1;
        self.quiet = 0;
        self.fresh_points(true);
        self.fresh_points(false);
        if surprised {
            self.tell(true, "They saw us first");
            self.begin_theirs();
        } else {
            self.tell(false, "Contact");
            self.phase = Phase::Ours;
        }
        self.field = None;
    }

    fn fresh_points(&mut self, ours: bool) {
        for u in self.units.iter_mut() {
            if u.ours == ours {
                u.ap = u.f.points();
                u.moved = false;
                u.thought = 0;
                u.reacted = false;
            }
        }
    }

    // ---- turns

    pub fn end_turn(&mut self) {
        match self.phase {
            Phase::Ours if !self.busy() => self.begin_theirs(),
            Phase::Stopped if !self.units.iter().any(|u| u.ours && u.act.is_some()) => {
                self.phase = Phase::Theirs;
                self.wait = 0.2;
            }
            _ => {}
        }
    }

    fn begin_theirs(&mut self) {
        self.phase = Phase::Theirs;
        self.fresh_points(false);
        self.turn = 0;
        self.wait = 0.5;
        self.throwing = false;
    }

    fn begin_ours(&mut self, s: &mut Survival) {
        self.phase = Phase::Ours;
        self.round += 1;
        self.rounds += 1;
        self.fresh_points(true);
        self.field = None;
        // wounds
        for i in 0..self.units.len() {
            if self.units[i].alive && self.units[i].bleeds {
                let hp = (self.units[i].hp - rules::BLOOD).max(1.0);
                self.heals(s, i, hp);
            }
        }
        if self.units.iter().any(|u| u.alive && u.seen && (!u.ours || u.who != rules::CAPTIVE)) {
            self.quiet = 0;
        } else {
            self.quiet += 1;
        }
        if self.quiet >= rules::QUIET || self.left(false) == 0 {
            self.phase = Phase::Free;
            self.tell(false, "Nobody in sight");
        }
    }

    fn heals(&mut self, s: &mut Survival, i: usize, hp: f64) {
        self.units[i].hp = hp;
        if let Some(k) = s.npcs.at(self.units[i].id) {
            s.npcs.list[k].needs.health = hp;
        }
    }

    // What the bodies say after the world's step: where they are, and who was hurt.
    fn feel(&mut self, s: &mut Survival) {
        for i in 0..self.units.len() {
            let k = match s.npcs.at(self.units[i].id) {
                Some(k) => k,
                None => continue,
            };
            if self.kit == Some(i) {
                continue; // (its bag is lent, and its hands are empty for so long)
            }
            let n = &mut s.npcs.list[k];
            let by = n.hurt_by.0;
            n.said = NOTHING;
            n.said_t = 0.0;
            n.needs.stamina = 100.0;
            n.needs.winded = false;
            let u = &mut self.units[i];
            if !u.alive {
                continue;
            }
            u.at = n.place();
            u.weapon = n.hands.weapon;
            u.loaded = n.hands.loaded[u.weapon as usize];
            u.spare = if weapon::def(u.weapon).gun { n.bag.count(weapon::def(u.weapon).ammo) } else { 0 };
            if n.needs.bleeding > 0 {
                n.needs.bleeding = 0;
                u.bleeds = true;
            }
            let lost = (u.hp - n.needs.health) * if n.dead { 1.0 } else { u.guard };
            if lost <= 0.01 && !n.dead {
                n.needs.health = u.hp; // (nothing heals by itself)
                continue;
            }
            if !n.dead {
                n.needs.health = u.hp - lost;
            }
            u.hp = n.needs.health.max(0.0);
            let head = [u.at[0], u.at[1], u.at[2] + 66.0];
            let (ours, seen) = (u.ours, u.seen);
            if n.dead {
                u.alive = false;
                u.act = None;
                u.seen = false;
            }
            let dead = n.dead;
            if ours || seen || dead {
                self.numbers.push(Number { at: head, text: format!("{:.0}", lost.max(1.0)), bad: ours, age: 0.0 });
            }
            let shooter = self.units.iter().position(|u| u.id == by);
            if dead {
                self.falls(i, shooter);
            } else if ours {
                self.say(i, Say::Hurt);
            } else {
                let at = shooter.map(|k| self.units[k].at);
                self.units[i].alert = true;
                self.units[i].knows = at.or(self.units[i].knows);
            }
        }
    }

    fn falls(&mut self, i: usize, by: Option<usize>) {
        self.field = None;
        if let Some(k) = by {
            self.units[k].kills += 1;
            if self.units[k].ours && !self.units[i].ours {
                self.say(k, Say::Kills);
            }
        }
        if !self.units[i].ours {
            if self.left(false) == 0 {
                self.tell(false, "That was the last of them");
            }
            return;
        }
        let name = self.units[i].f.name;
        self.tell(true, &format!("{} is dead", name));
        let friend = self.units.iter().position(|u| u.ours && u.alive && !u.bound);
        if let Some(f) = friend {
            self.say(f, Say::Loss);
        }
        if self.chosen == i {
            self.next(1);
        }
    }

    // The next of ours that can do something.
    pub fn next(&mut self, step: usize) {
        let n = self.units.len();
        for d in 1..n + 1 {
            let i = (self.chosen + d * step) % n;
            if self.units[i].ours && self.units[i].alive && !self.units[i].bound {
                self.choose(i);
                return;
            }
        }
    }

    pub fn choose(&mut self, i: usize) {
        if self.chosen != i {
            self.field = None;
            self.throwing = false;
        }
        self.chosen = i;
    }

    // One of theirs who has points left shoots into the way of one of ours, or one of ours may.
    fn into_the_way(&mut self, world: &World) {
        if self.first.is_some() {
            return;
        }
        let walker = match self.units.iter().position(|u| matches!(u.act, Some(Act::Walk { .. }))) {
            Some(w) => w,
            None => return,
        };
        if self.phase == Phase::Ours && self.units[walker].seen {
            for e in 0..self.units.len() {
                let u = &self.units[e];
                if u.ours || !u.fights() || !u.alert || u.reacted || u.loaded == 0 || u.ap < rules::cost(u.weapon) {
                    continue;
                }
                let odds = self.odds(world, e, walker, 0, 0);
                if odds < 0.15 {
                    continue;
                }
                self.units[e].reacted = true; // (asked once)
                let p = rules::interrupts(self.units[e].f.agility, self.units[walker].f.agility) * 0.7;
                if (self.dice.next_f32() as f64) < p && self.order_shoot(world, e, walker, 0, false) {
                    self.first = Some(e);
                    return;
                }
            }
        }
        if self.phase == Phase::Theirs && self.units[walker].seen && !self.units[walker].reacted {
            self.units[walker].reacted = true;
            let theirs = self.units[walker].f.agility;
            for m in 0..self.units.len() {
                let u = &self.units[m];
                if !u.ours || !u.fights() || u.bound || u.loaded == 0 || u.ap < rules::cost(u.weapon) {
                    continue;
                }
                let p = rules::interrupts(u.f.agility, theirs);
                if self.odds(world, m, walker, 0, 0) > 0.05 && (self.dice.next_f32() as f64) < p {
                    self.phase = Phase::Stopped;
                    self.choose(m);
                    self.view.look_at(self.units[walker].at);
                    let name = self.units[m].f.name;
                    self.tell(false, &format!("{} is quicker", name));
                    return;
                }
            }
        }
    }

    // ---- what one is doing: its Controls for this frame. True: it is done.

    fn acts(&mut self, world: &mut World, s: &mut Survival, i: usize, dt: f64) -> bool {
        let k = match s.npcs.at(self.units[i].id) {
            Some(k) => k,
            None => return true,
        };
        let mut act = match self.units[i].act.take() {
            Some(a) => a,
            None => return true,
        };
        let here = self.units[i].at;
        let low = self.units[i].low;
        let mut c = Controls::still();
        c.sneak = low;
        let mut done = false;
        let faces = |c: &mut Controls, look: f32, to: [f64; 3]| {
            let turn = wrap(yaw_to(here, to) - look);
            c.turn = (turn * 0.5).max(-0.28).min(0.28);
            turn.abs()
        };
        match &mut act {
            Act::Walk { way, k: at, stuck, turned, near, then } => {
                let to = way[*at];
                let far = flat(here, to);
                let last = *at + 1 == way.len();
                if far < if last { 6.0 } else { 14.0 } {
                    *at += 1;
                    *stuck = 0.0;
                    *near = 1.0e9;
                    if last {
                        done = true;
                    }
                } else {
                    let turn = faces(&mut c, s.npcs.list[k].look, to);
                    c.ahead = if turn < 0.9 { if last && far < 40.0 { 0.55 } else { 1.0 } } else { 0.0 };
                    c.sprint = !low && far > 60.0;
                    let (dx, dy) = ((to[0] - here[0]) / far, (to[1] - here[1]) / far);
                    if let Some(d) = world.door_ahead(here[0], here[1], here[2], BODY_RADIUS, dx, dy, 26.0, 0.5) {
                        let (x, y, z) = world.door_place(d);
                        world.set_door(d, true);
                        s.event(EventKind::Door, x, y, z, BY_ANOTHER);
                    }
                    if far < *near - 1.0 {
                        *near = far;
                        *stuck = 0.0;
                    } else if turn < 0.9 {
                        *stuck += dt;
                    }
                    if *stuck > 0.4 && last && far < 45.0 {
                        done = true; // (beside somebody, who keeps him off)
                    } else if *stuck > 0.6 {
                        // (something that the squares do not know is in the way: from now on they do, and he goes round it)
                        self.grid.shut(here[0] + dx * 18.0, here[1] + dy * 18.0, here[0], here[1]);
                        self.field = None;
                        let goal = way[way.len() - 1];
                        let round = match (self.field_from(i, 1.0e6), self.grid.nearest(goal[0], goal[1], 2, &self.others(i))) {
                            (Some(f), Some(c)) => self.grid.way(&f, c),
                            _ => Vec::new(),
                        };
                        *turned += 1;
                        *stuck = 0.0;
                        *near = 1.0e9;
                        *at = 0;
                        if round.is_empty() || *turned > 6 {
                            done = true; // here, then
                        } else {
                            *way = round;
                        }
                    }
                }
                if done {
                    let then = *then;
                    self.units[i].act = None;
                    s.npcs.list[k].controls = c;
                    self.field = None;
                    if let Some(j) = then {
                        let o = if self.units[j].bound { Order::Loose(j) } else { Order::Mend(j) };
                        let _ = self.order(world, i, o);
                    }
                    return true;
                }
            }
            Act::Shoot { at, rounds, nth, aims, t, out } => {
                let j = *at;
                *t += dt;
                c.aim = true;
                let eye = self.units[i].eye();
                let (share, point) = exposed(world, eye, self.units[j].at, self.units[j].low, &mut self.near);
                let to = point.unwrap_or([self.units[j].at[0], self.units[j].at[1], self.units[j].at[2] + 30.0]);
                let far = flat(eye, to).max(1.0);
                let pitch = atan2((to[2] - eye[2]) as f32, far as f32);
                let turn = if *rounds > 0 || *t < 0.3 { faces(&mut c, s.npcs.list[k].look, to) } else { 0.0 };
                c.tilt = (pitch - s.npcs.list[k].pitch).max(-0.2).min(0.2);
                if *out {
                    if s.npcs.list[k].hands.lay.is_none() {
                        // it has left
                        *out = false;
                        *rounds -= 1;
                        *nth += 1;
                        *t = 0.0;
                        c.fire = false;
                        let at = self.units[i].at;
                        let quiet = rules::muffled(&self.units[i].parts);
                        self.alarm(at, if quiet { rules::HEARS_MUFFLED } else { rules::HEARS });
                        if self.units[i].ours {
                            for u in self.units.iter_mut() {
                                if !u.ours && u.alive && u.knows.is_none() && !quiet {
                                    u.knows = Some(at);
                                }
                            }
                        } else {
                            self.units[i].seen = true; // (the flash gives him away)
                            self.units[i].last = Some(at);
                        }
                    } else {
                        c.fire = true;
                    }
                    if *t > 3.0 {
                        s.npcs.list[k].hands.lay = None;
                        done = true;
                    }
                } else if *rounds == 0 {
                    done = *t > 0.55;
                } else if *t > 4.0 {
                    done = true;
                } else if turn < 0.05 && *t > if *nth > 0 { 0.11 } else { 0.45 + 0.18 * *aims as f64 } {
                    let u = &self.units[i];
                    let p = rules::chance(u.f.aim, u.weapon, &u.parts, far / METRE, *aims, low, share, *nth);
                    let roll = self.dice.next_f32() as f64;
                    let mut aim = to;
                    if roll < p {
                        if roll < 0.14 * p {
                            // (one of seven goes for the head, if that is to be seen)
                            let up = npc::stature(if self.units[j].low { 1.0 } else { 0.0 }, 0.0);
                            let head = [self.units[j].at[0], self.units[j].at[1], self.units[j].at[2] + 55.0 * up];
                            if clear(world, eye, head, &mut self.near) {
                                aim = head;
                            }
                        }
                    } else {
                        // past him: to a side, or over his head
                        let side = if self.dice.next_u32() & 256 == 0 { 1.0 } else { -1.0 };
                        let off = npc::GIRTH + weapon::HIT_SLACK + 5.0 + 24.0 * self.dice.next_f32() as f64;
                        let (sx, sy) = (-(to[1] - eye[1]) / far, (to[0] - eye[0]) / far);
                        let mid = self.units[j].at;
                        aim = [mid[0] + sx * side * off, mid[1] + sy * side * off, to[2] - 6.0 + 22.0 * self.dice.next_f32() as f64];
                    }
                    let flat_far = flat(eye, aim).max(1.0);
                    let n = &mut s.npcs.list[k];
                    n.hands.lay = Some(Lay { from: eye, yaw: atan2((aim[1] - eye[1]) as f32, (aim[0] - eye[0]) as f32) as f64, pitch: atan2((aim[2] - eye[2]) as f32, flat_far as f32) as f64 });
                    n.hands.wait = 0.0;
                    n.hands.draw = 0.0;
                    n.hands.pulled = false;
                    c.fire = true;
                    *out = true;
                    if roll >= p {
                        let at = self.units[j].at;
                        self.numbers.push(Number { at: [at[0], at[1], at[2] + 66.0], text: String::from("Miss"), bad: false, age: 0.0 });
                        if *nth == 0 && self.dice.next_u32() & 0x300 == 0 {
                            self.say(i, Say::Misses);
                        }
                    }
                }
            }
            Act::Throw { to, t, thrown } => {
                *t += dt;
                faces(&mut c, s.npcs.list[k].look, *to);
                if !*thrown && *t > 0.5 {
                    *thrown = true;
                    let off = flat(here, *to) * (1.0 - self.units[i].f.aim) * 0.22;
                    let to = [to[0] + (self.dice.next_f32() as f64 * 2.0 - 1.0) * off, to[1] + (self.dice.next_f32() as f64 * 2.0 - 1.0) * off, to[2]];
                    let from = eyes(here, false);
                    let far = flat(from, to);
                    let fly = 0.6 + far / 900.0;
                    let v = [(to[0] - from[0]) / fly, (to[1] - from[1]) / fly, (to[2] + 3.0 - from[2]) / fly + 0.5 * blast::GRAVITY * fly];
                    s.light(blast::GRENADE, item::GRENADE, from, v, fly + 0.5, self.units[i].id);
                    s.event(EventKind::Throws, from[0], from[1], from[2], item::GRENADE as f64);
                    self.view.look_at(to);
                    self.renew = true;
                }
                done = *thrown && s.blasts.lit.is_empty() && *t > 2.2 || *t > 8.0;
                if done {
                    let at = *to;
                    self.alarm(at, rules::HEARS);
                }
            }
            Act::Reload { t } => {
                *t += dt;
                let n = &s.npcs.list[k];
                let w = n.hands.weapon;
                c.reload = n.hands.reload <= 0.0;
                done = *t > 0.3 && n.hands.reload <= 0.0 && (n.hands.loaded[w as usize] >= weapon::def(w).magazine || n.bag.count(weapon::def(w).ammo) == 0) || *t > 5.0;
            }
            Act::Mend { whom, t } => {
                let j = *whom;
                *t += dt;
                if i != j {
                    faces(&mut c, s.npcs.list[k].look, self.units[j].at);
                }
                c.sneak = true;
                if *t > 1.4 {
                    done = true;
                    self.units[i].bandages = self.units[i].bandages.saturating_sub(1);
                    self.units[j].bleeds = false;
                    let hp = (self.units[j].hp + rules::MENDS * (0.35 + 0.65 * self.units[i].f.medic)).min(self.units[j].f.health);
                    let gain = hp - self.units[j].hp;
                    self.heals(s, j, hp);
                    let at = self.units[j].at;
                    self.numbers.push(Number { at: [at[0], at[1], at[2] + 66.0], text: format!("+{:.0}", gain), bad: false, age: 0.0 });
                    self.say(j, Say::Mended);
                }
            }
            Act::Loose { whom, t } => {
                let j = *whom;
                *t += dt;
                faces(&mut c, s.npcs.list[k].look, self.units[j].at);
                c.sneak = true;
                if *t > 1.6 {
                    done = true;
                    self.units[j].bound = false;
                    self.units[j].low = false;
                    self.units[j].ap = self.units[j].f.points();
                    self.say(j, Say::Freed);
                    self.tell(false, "Bring Linnet back to the truck");
                }
            }
        }
        s.npcs.list[k].controls = c;
        if done {
            self.field = None;
        } else {
            self.units[i].act = Some(act);
        }
        done
    }

    // Nobody sees him go: he is there at once, or where he comes into sight.
    fn unseen_way(&mut self, world: &World, s: &mut Survival, i: usize) {
        if self.units[i].seen || self.units[i].ours {
            return;
        }
        let way = match &self.units[i].act {
            Some(Act::Walk { way, k: 0, .. }) => way.clone(),
            _ => return,
        };
        let watchers: Vec<[f64; 3]> = self.units.iter().filter(|u| u.ours && u.alive && !u.bound).map(|u| u.eye()).collect();
        let low = self.units[i].low;
        let mut p = self.units[i].at;
        let start = p;
        for (n, q) in way.iter().enumerate() {
            let far = flat(p, *q);
            let steps = (far / 45.0).ceil().max(1.0) as i32;
            for k in 1..steps + 1 {
                let t = k as f64 / steps as f64;
                let at = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t];
                if watchers.iter().any(|w| flat(*w, at) < rules::SEES * METRE && sees(world, *w, at, low, &mut self.near)) {
                    let back = (k - 1) as f64 / steps as f64;
                    let from = [p[0] + (q[0] - p[0]) * back, p[1] + (q[1] - p[1]) * back, p[2] + (q[2] - p[2]) * back];
                    if flat(from, start) > 1.0 {
                        self.puts(world, s, i, from, yaw_to(p, *q));
                    }
                    if let Some(Act::Walk { k, .. }) = self.units[i].act.as_mut() {
                        *k = n;
                    }
                    return;
                }
            }
            p = *q;
        }
        let from = if way.len() > 1 { way[way.len() - 2] } else { start };
        self.puts(world, s, i, p, yaw_to(from, p));
        self.units[i].act = None;
        self.wait = 0.02;
    }

    pub fn puts(&mut self, world: &World, s: &mut Survival, i: usize, at: [f64; 3], yaw: f32) {
        if let Some(k) = s.npcs.at(self.units[i].id) {
            let n = &mut s.npcs.list[k];
            n.put(at, yaw);
            n.before = n.feet;
            n.within = world.indoors(at[0], at[1], at[2] + 30.0); // (who counts as indoors sleeps wherever no house is open)
        }
        self.units[i].at = at;
    }

    // ---- a frame

    fn rests(&self, s: &mut Survival, i: usize) {
        if let Some(k) = s.npcs.at(self.units[i].id) {
            let n = &mut s.npcs.list[k];
            let mut c = Controls::still();
            c.sneak = self.units[i].low || self.units[i].bound;
            // in turns one keeps an eye on the nearest one sees
            if self.in_turns() && self.units[i].f.gun.is_some() && (self.units[i].ours || self.units[i].alert) {
                let u = &self.units[i];
                let to = self.units.iter().filter(|o| o.ours != u.ours && o.alive && o.seen && !o.bound).min_by(|a, b| u.metres(a.at).total_cmp(&u.metres(b.at))).map(|o| o.at).or(if u.ours { None } else { u.knows });
                if let Some(to) = to {
                    if flat(u.at, to) > 1.0 {
                        c.turn = (wrap(yaw_to(u.at, to) - n.look) * 0.3).max(-0.15).min(0.15);
                    }
                    c.aim = u.seen || u.ours;
                }
            }
            n.controls = c;
        }
    }

    // The rounds of those who suspect nothing, and who looks for somebody whom nobody sees any more.
    fn walks_round(&mut self, world: &World, i: usize, dt: f64) {
        if self.units[i].act.is_some() || self.units[i].ours || !self.units[i].alive {
            return;
        }
        self.units[i].pause -= dt;
        if self.units[i].pause > 0.0 {
            return;
        }
        self.units[i].pause = 1.5 + 3.0 * self.dice.next_f32() as f64;
        if let Some(at) = self.units[i].knows {
            if self.units[i].metres(at) > 5.0 {
                let _ = self.goes_near(world, i, at, 9.0);
            } else {
                self.units[i].knows = None;
                self.shout(i, false);
            }
            return;
        }
        if !self.units[i].route.is_empty() {
            self.units[i].leg = (self.units[i].leg + 1) % self.units[i].route.len();
            let to = self.units[i].route[self.units[i].leg];
            if let Some(c) = self.grid.nearest(to[0], to[1], 4, &self.others(i)) {
                let _ = self.order_walk(i, c, None);
            }
        }
    }

    // Some way towards a place, no more than so many metres, and no farther from home than he may.
    pub(crate) fn goes_near(&mut self, _world: &World, i: usize, to: [f64; 3], metres: f64) -> bool {
        let f = match self.field_from(i, 1.0e6) {
            Some(f) => f,
            None => return false,
        };
        let taken = self.others(i);
        let goal = match self.grid.nearest(to[0], to[1], 6, &taken) {
            Some(c) if f.reached(c) => c,
            _ => return false,
        };
        let most = (metres * METRE).min(f.far(goal));
        // back along the way until it is near enough
        let way = self.grid.way(&f, goal);
        let mut p = self.units[i].at;
        let mut left = most;
        let mut stop = p;
        for q in way.iter() {
            let far = flat(p, *q);
            if far >= left {
                let t = left / far.max(1.0);
                stop = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, q[2]];
                break;
            }
            left -= far;
            p = *q;
            stop = *q;
        }
        let u = &self.units[i];
        if u.hold > 0.0 && flat(stop, u.home) > u.hold {
            return false;
        }
        match self.grid.nearest(stop[0], stop[1], 4, &taken) {
            Some(c) if flat(self.grid.place(c), self.units[i].at) > 15.0 => self.order_walk(i, c, None),
            _ => false,
        }
    }

    pub(crate) fn step(&mut self, world: &mut World, s: &mut Survival) {
        let dt = self.dt;
        self.t += dt;
        for u in self.units.iter_mut() {
            u.said_for = (u.said_for - dt).max(0.0);
        }
        for n in self.numbers.iter_mut() {
            n.age += dt;
        }
        self.numbers.retain(|n| n.age < NUMBERS);
        self.told_for = (self.told_for - dt).max(0.0);
        self.wait = (self.wait - dt).max(0.0);
        self.feel(s);
        if !self.stood && self.t > 0.5 {
            self.stood = true;
            self.renew = true;
        }
        if self.renew && s.blasts.lit.is_empty() && s.blasts.booms.iter().all(|b| b.age > 0.5) {
            self.renew = false;
            self.grid = Grid::new(world, (self.site[0], self.site[1]), HALF, (self.exit[0], self.exit[1]));
            self.field = None;
        }
        if self.phase != Phase::Brief && !self.over() {
            self.took += dt;
            self.looks -= dt;
            if self.looks <= 0.0 {
                self.looks = LOOKS;
                self.look_round(world, s);
            }
            self.ends();
        }
        match self.phase {
            Phase::Free => {
                for i in 0..self.units.len() {
                    if self.units[i].ours {
                        self.units[i].pause = (self.units[i].pause - dt).max(0.0);
                    }
                    self.walks_round(world, i, dt);
                }
                if self.auto && !self.units.iter().any(|u| u.ours && u.act.is_some()) {
                    self.plays_free(world);
                }
            }
            Phase::Ours | Phase::Stopped if self.auto && !self.units.iter().any(|u| u.act.is_some() && (self.phase == Phase::Ours || u.ours)) && self.wait <= 0.0 => self.plays(world),
            Phase::Theirs => self.theirs(world, s),
            _ => {}
        }
        if self.phase == Phase::Stopped && !self.units.iter().any(|u| u.ours && (u.act.is_some() || u.fights() && u.loaded > 0 && u.ap >= rules::cost(u.weapon))) {
            self.end_turn(); // (nobody can do anything about it any more)
        }
        if self.in_turns() {
            self.into_the_way(world);
        }
        // whoever has something to do does it; in turns it is one, and who shoots into his way goes before him
        for i in 0..self.units.len() {
            if !self.units[i].alive {
                continue;
            }
            let waits = self.first.map_or(false, |f| f != i) || self.phase == Phase::Stopped && !self.units[i].ours || self.over() || self.phase == Phase::Brief;
            if self.units[i].act.is_some() && !waits {
                if self.acts(world, s, i, dt) && self.first == Some(i) {
                    self.first = None;
                }
            } else {
                self.rests(s, i);
            }
        }
        if self.first.map_or(false, |f| self.units[f].act.is_none()) {
            self.first = None;
        }
    }

    fn theirs(&mut self, world: &mut World, s: &mut Survival) {
        if self.busy() {
            return;
        }
        while self.turn < self.units.len() && (self.units[self.turn].ours || !self.units[self.turn].alive || self.units[self.turn].thought >= FOLLOWS) {
            self.turn += 1;
        }
        if self.turn >= self.units.len() {
            self.begin_ours(s);
            return;
        }
        let i = self.turn;
        self.units[i].thought += 1;
        let o = self.thinks(world, i);
        if self.units[i].act.is_none() && (o == Order::Done || !self.order(world, i, o)) {
            self.turn += 1;
            return;
        }
        self.unseen_way(world, s, i);
        if self.units[i].seen {
            self.view.look_at(self.units[i].at);
            self.wait = 0.25;
        }
    }

    fn ends(&mut self) {
        let c = match self.captive() {
            Some(c) => c,
            None => return,
        };
        let done = if !self.units[c].alive || self.left(true) == 0 {
            Some(false)
        } else if !self.units[c].bound && flat(self.units[c].at, self.exit) < EXIT {
            Some(true)
        } else {
            None
        };
        if let Some(won) = done {
            self.phase = Phase::Over(won);
            for i in 0..self.units.len() {
                self.units[i].act = None;
            }
            if won {
                if let Some(i) = self.units.iter().position(|u| u.ours && u.alive && u.who != rules::CAPTIVE) {
                    self.say(i, Say::Home);
                }
            }
        }
    }

    // Other dice (survivalcheck's DICE).
    pub fn stir(&mut self) {
        self.runs = self.runs.wrapping_add(1);
        self.dice = Rng::new(0x5a17 ^ self.runs.wrapping_mul(0x9e37_79b1) | 1);
    }

    pub(crate) fn mix(&self, m: &mut Mix) {
        m.long(self.t);
        m.int(self.rounds as i64);
        m.word(self.dice.state as u64);
        m.int(self.chosen as i64);
        for u in self.units.iter() {
            m.long(u.hp);
            m.int(u.ap as i64);
            m.long(u.at[0]);
            m.long(u.at[1]);
        }
    }
}

// Who stands where at the start: x, y from the middle of the base (south is +), who, how far from there he goes (0: anywhere), and his round.
type Post = (f64, f64, usize, f64, &'static [(f64, f64)]);
const POSTS: [Post; 11] = [
    (-190.0, 1070.0, rules::GUARD, 500.0, &[]),
    (-330.0, 1060.0, rules::RAIDER, 0.0, &[(-330.0, 1060.0), (-900.0, 1060.0)]),
    (70.0, 500.0, rules::RAIDER, 0.0, &[(70.0, 760.0), (70.0, -700.0), (-60.0, -900.0)]),
    (-900.0, 380.0, rules::GUNNER, 0.0, &[(-960.0, 420.0), (-960.0, -940.0), (-300.0, -940.0)]),
    (495.0, 700.0, rules::GUNNER, 700.0, &[]),
    (-545.0, 520.0, rules::GUARD, 0.0, &[]),
    (-250.0, 940.0, rules::RAIDER, 0.0, &[]),
    (-600.0, 90.0, rules::GUNNER, 450.0, &[]),
    (-40.0, -1010.0, rules::SHARP, 250.0, &[]),
    (-650.0, -520.0, rules::GUARD, 300.0, &[]),
    (-420.0, -540.0, rules::MAJOR, 350.0, &[]),
];
const CAPTIVE_AT: (f64, f64) = (-760.0, -620.0);
// What stands about in the yard: x, y, the way it faces in degrees, the colour.
const WRECKS: [(&str, f64, f64, i32, i32); 6] = [
    ("car pickup", -50.0, 640.0, 25, 1),
    ("car sedan", 70.0, 210.0, 80, 3),
    ("car pickup", -60.0, -240.0, 100, 2),
    ("car sedan", 60.0, -640.0, 15, 4),
    ("car sedan", -230.0, 1400.0, 60, 5),
    ("car sedan", -930.0, -170.0, 85, 1),
];

// Rocks before the walls, to go from one to the next: x, y, size.
const ROCKS: [(f64, f64, f64); 10] = [
    (-120.0, 1290.0, 1.0),
    (-420.0, 1300.0, 1.2),
    (-700.0, 1260.0, 1.0),
    (190.0, 1330.0, 1.2),
    (480.0, 1290.0, 1.0),
    (-330.0, 1560.0, 1.1),
    (60.0, 1500.0, 1.2),
    (-60.0, -1330.0, 1.1),
    (240.0, -1300.0, 1.0),
    (-330.0, -1290.0, 1.0),
];

impl Game {
    // Squad from the beginning, in this world: call it last, as enable_survival, which it does itself. False: this island has no base.
    pub fn enable_squad(&mut self) -> bool {
        self.mode = mode::SQUAD;
        self.ballistics = Some(false);
        self.npcs_on = true;
        self.newcomers = false;
        self.onslaught.stop();
        self.enable_survival();
        self.start_squad()
    }

    fn squad_site(&mut self) -> Option<[f64; 3]> {
        let seed = self.world.seed;
        self.world.cache.ready_isle(&seed);
        let (sx, sy) = self.start_place();
        let mut best: Option<(f64, [f64; 3])> = None;
        if let Some(r) = self.world.cache.laid(&seed) {
            for s in r.sites.iter() {
                let s = s.2;
                // (the one nearest to where the others begin: on the main island, if there is one)
                let far = (s.x - sx).hypot(s.y - sy) + if s.x.hypot(s.y) > seed.island as f64 { 1.0e9 } else { 0.0 };
                if s.kind == BASE && best.map_or(true, |b| far < b.0) {
                    best = Some((far, [s.x, s.y, s.z]));
                }
            }
        }
        best.map(|b| b.1)
    }

    // Where the four get out: before the south gate, where the wall or the ground hides them from as many of the others as may be.
    fn squad_truck(&self, site: [f64; 3]) -> [f64; 3] {
        let mut best = [site[0], site[1] + 1650.0, site[2]];
        let mut least = 1.0e12;
        for ky in 0..6 {
            for kx in -9..10 {
                let (x, y) = (site[0] + kx as f64 * 100.0, site[1] + 1420.0 + ky as f64 * 50.0);
                let z = self.world.footing(x, y);
                let mut worth = 0.4 * (x - site[0]).abs() + 2.0 * (z - site[2]).abs();
                if self.world.water_over(x, y) > 0.0 {
                    worth += 1.0e6;
                }
                for p in POSTS.iter() {
                    let (px, py) = (site[0] + p.0, site[1] + p.1);
                    let mut hidden = false;
                    for k in 1..24 {
                        let t = k as f64 / 24.0;
                        let (ax, ay) = (px + (x - px) * t, py + (y - py) * t);
                        let az = (site[2] + EYES) * (1.0 - t) + (z + EYES) * t;
                        // (the wall is 64 high, but for the gate)
                        let wall = (ay - site[1] - 1140.0).abs() < 0.5 * (y - py) / 24.0 + 1.0 && (ax - site[0]).abs() > 136.0;
                        hidden = hidden || az < self.world.footing(ax, ay) || wall && az < site[2] + 64.0;
                    }
                    if !hidden {
                        worth += 4000.0;
                    }
                }
                if worth < least {
                    least = worth;
                    best = [x, y, z];
                }
            }
        }
        best
    }

    // The mission from its beginning.
    pub(crate) fn start_squad(&mut self) -> bool {
        let (runs, was, auto, packed) = match self.squad.take() {
            Some(q) => (q.runs + 1, q.was, q.auto, q.packed),
            None => (0, self.world.edits.clone(), false, Packed::new()),
        };
        let site = match self.squad_site() {
            Some(s) => s,
            None => return false,
        };
        let _ = self.teleport(site[0], site[1], 0.0);
        let exit = self.squad_truck(site);
        // the wrecks and the truck, on top of what is changed already
        let name = crate::seeds::seed_name(self.world.seed_idx);
        let mut text = format!("world {} {}\n", name, if self.world.organic { "organic" } else { "grid" });
        // (from above the trees would hide everybody)
        text += &format!("remove tree {:.0} {:.0} within 2000\n", site[0], site[1]);
        for r in ROCKS.iter() {
            text += &format!("place rock {:.0} {:.0} size {}\n", site[0] + r.0, site[1] + r.1, r.2);
        }
        for w in WRECKS.iter() {
            text += &format!("place {} {:.0} {:.0} turn {} paint {}\n", w.0, site[0] + w.1, site[1] + w.2, w.3, w.4);
        }
        text += &format!("place car pickup {:.0} {:.0} turn 80 paint 0\n", exit[0] + 130.0, exit[1] + 60.0);
        let (more, wrong) = worldgen::edits::read(&text);
        for w in wrong.iter() {
            eprintln!("squad: {}", w.1);
        }
        let mut edits = was.clone();
        if edits.is_empty() {
            edits = more;
        } else {
            edits.removals.extend(more.removals.iter().copied());
            edits.places.extend(more.places.iter().copied());
        }
        self.world.raise_ruins(true);
        self.world.set_edits(edits);
        self.world.reset_doors();
        let _ = self.teleport(site[0], site[1], 0.0);
        self.new_life();
        self.ch.x = site[0];
        self.ch.y = site[1];
        self.snap = true;
        let (cx, cy) = ((site[0] / 1000.0).floor() as i32, (site[1] / 1000.0).floor() as i32);
        self.world.settle(cx, cy, 2);
        let grid = Grid::new(&mut self.world, (site[0], site[1]), HALF, (exit[0], exit[1]));
        let s = match self.survival.as_mut() {
            Some(s) => s,
            None => return false,
        };
        s.foes.nobody = true;
        s.foes.list.clear();
        s.loot.started = true;
        s.loot.ground.clear();
        s.director.on = false;
        s.wildlife.set_on(false);
        s.npcs.ghost = true;
        s.npcs.list.clear();
        s.clock.hour = HOUR;
        let mut units: Vec<Unit> = Vec::new();
        let mut taken: Vec<[f64; 3]> = Vec::new();
        let (ex, ey) = (exit[0] - site[0], exit[1] - site[1]);
        let ours = [(ex - 70.0, ey - 10.0), (ex, ey - 50.0), (ex + 65.0, ey), (ex, ey + 40.0), CAPTIVE_AT];
        for i in 0..ours.len() + POSTS.len() {
            let mine = i < ours.len();
            let post = if mine { (ours[i].0, ours[i].1, i, 0.0, &[] as &'static [(f64, f64)]) } else { POSTS[i - ours.len()] };
            let f = if mine { rules::SQUAD[post.2] } else { rules::FOES[post.2] };
            let at = match grid.nearest(site[0] + post.0, site[1] + post.1, 14, &taken) {
                Some(c) => grid.place(c),
                None => {
                    eprintln!("squad: no place for {} at {:.0} {:.0}", f.name, post.0, post.1);
                    continue;
                }
            };
            taken.push(at);
            let yaw = if mine || post.2 == rules::GUNNER && post.0 > 0.0 { 0.0 } else { fang::math::PI };
            let inside = self.world.indoors(at[0], at[1], at[2] + 30.0);
            let id = s.npc_spawn(&self.world, Newcomer { role: Role::Fighter, nature: Nature::Hostile, level: Level::Rookie, band: if mine { 1 } else { 2 }, number: i as u8, at: at, indoors: inside, yaw: yaw, kit: false });
            let mut kit: Vec<(item::ItemId, u16)> = Vec::new();
            if let Some(g) = f.gun {
                kit.push((g, 1));
                kit.push(f.rounds);
            }
            s.npc_gives(id, &kit);
            let look = looks_of(mine, post.2, id);
            if let Some(k) = s.npcs.at(id) {
                let n = &mut s.npcs.list[k];
                n.driver = Driver::Outside;
                n.wears = Some(look);
                n.needs.health = f.health;
            }
            units.push(Unit {
                id: id,
                ours: mine,
                who: post.2,
                f: f,
                look: look,
                first: look,
                fitted: Fitted::new(),
                parts: [None; 4],
                guard: 1.0,
                bound: mine && post.2 == rules::CAPTIVE,
                at: at,
                hp: f.health,
                alive: true,
                ap: f.points(),
                low: false,
                aims: 0,
                burst: false,
                weapon: weapon::FISTS,
                loaded: 0,
                spare: 0,
                grenades: f.grenades,
                bandages: f.bandages,
                bleeds: false,
                seer: None,
                seen: false,
                last: None,
                alert: false,
                knows: None,
                notices: 0.0,
                home: at,
                hold: post.3,
                route: post.4.iter().map(|p| [site[0] + p.0, site[1] + p.1, site[2]]).collect(),
                leg: 0,
                pause: 2.0,
                act: None,
                moved: false,
                thought: 0,
                reacted: false,
                said: String::new(),
                said_for: 0.0,
                kills: 0,
            });
        }
        let mut q = Squad {
            site: site,
            grid: grid,
            exit: exit,
            units: units,
            phase: Phase::Brief,
            round: 0,
            rounds: 0,
            quiet: 0,
            turn: 0,
            first: None,
            chosen: 0,
            auto: auto,
            roofs: false,
            throwing: false,
            view: View::new([exit[0], exit[1] - 120.0, exit[2]]),
            hover: Hover::none(),
            field: None,
            field_of: (0, 0, [0, 0]),
            numbers: Vec::new(),
            told: String::new(),
            told_for: 0.0,
            bad: false,
            t: 0.0,
            took: 0.0,
            wait: 0.0,
            looks: 0.0,
            renew: true, // (the cars stand in the way only a few steps later)
            stood: false,
            held: (!0, 0xff),
            kit: None,
            wants: None,
            grabs: false,
            packed: packed,
            dt: 0.0,
            dice: Rng::new(0x5a17 ^ runs.wrapping_mul(0x9e37_79b1) | 1),
            near: Vec::new(),
            runs: runs,
            was: was,
        };
        q.equip(s);
        q.feel(s);
        self.squad = Some(q);
        true
    }

    pub fn squad_again(&mut self) -> bool {
        self.start_squad()
    }

    // In Game::update_horde, before survival's step: what everybody does in this frame.
    pub(crate) fn squad_step(&mut self) {
        let (q, s) = match (self.squad.as_mut(), self.survival.as_mut()) {
            (Some(q), Some(s)) => (q, s),
            _ => return,
        };
        // (whoever sits before the screen has no body there)
        s.npcs.ghost = true;
        s.needs = survival::needs::Needs::new();
        s.dead = false;
        s.torch = false;
        s.clock.hour = HOUR;
        if q.dt > 0.0 {
            q.step(&mut self.world, s);
            for u in q.units.iter() {
                if let Some(k) = s.npcs.at(u.id) {
                    s.npcs.list[k].hidden = !u.ours && u.alive && !u.seen;
                }
            }
        }
    }
}

// The way one looks, as a vector over the ground.
pub fn ahead(yaw: f32) -> (f64, f64) {
    (-(sin(yaw) as f64), -(cos(yaw) as f64))
}
