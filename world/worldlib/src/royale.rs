// royale - a round of last one standing, alone against bots (docs/design/modes.md, "Battle Royale, alone against bots"; the mode: survival's
// ROYALE). Twelve begin with nothing on a ring round a town, the player at one seat of it and bots of mixed levels at the others; weapons lie
// about; a circle closes in stages (survival::royale, which says where it is) and hurts who is outside; the last one alive wins. Enter after
// that, or after death, begins the next round in another town with other loot. No zombies, no strangers, no raids.
//
// Two halves. Game: begin_royale and lay_royale, which pick the town, load the world round it and put everybody and everything there.
// Survival: royale_step, once a step after the NPCs, which moves the circle, hurts the player outside and says who is left. All of it is
// decided by the seeds and the input.

use fang::math::{atan2, cos, sin, TWO_PI};
use fang::rng::Rng;
use survival::bag::Stack;
use survival::item::{self, ItemId};
use survival::needs::{End, BLEED_CLOT};
use survival::npc::{self, Mix, Nature, Role};
use survival::royale::{self, Now, Ring, SEATS, START_R};
use survival::weapon;
use worldgen::roads::{town_at, HAMLET};

use crate::game::Game;
use crate::survive::{EventKind, Survival};
use crate::survive_loot::Loot;
use crate::survive_npcs::{dress, Circle, Newcomer, Npc, PLAYER};
use crate::world::World;

const SEAT_R: f64 = START_R as f64 * 0.88;    // the ring they begin on
const SCATTER_R: f64 = START_R as f64 * 0.90; // and where the weapons lie
const NEAR: i32 = 7;                          // chunks to each side of the town's middle that are loaded before anybody is put there
const ROOMS_KEEP: i32 = 14;                   // chunks: a house that has opened stays open this far off, so that nobody is shut in one
const PLACES: usize = 48;                       // weapons that lie out of doors; the most are in the houses (survival::loot::round_room)
const REACH: f64 = 4.0 * START_R as f64;      // everybody is awake across the whole circle, wherever the player stands in it
const TOWN_UNITS: f64 = 40.0 * 960.0;         // roads.rs: a region of the lattice has one town at most
const LAND: usize = 22;                       // of 25 places in the circle that have to be dry
const TRIES: usize = 24;                      // towns looked at before the best of a bad lot is taken
const SHARES: [f64; 4] = [0.35, 0.35, 0.2, 0.1]; // rookies, regulars, veterans, elites (as tools/npc-arena.sh royale)

// What goes on from round to round (Game::royale).
pub struct Royale {
    pub first: u32,  // the seed of the first round
    pub number: u32, // rounds begun before this one
    next_town: usize,
    last_town: Option<(i32, i32)>,
}

impl Royale {
    pub fn new(first: u32) -> Royale {
        Royale { first: first, number: 0, next_town: 0, last_town: None }
    }

    // The seed of the round that goes on.
    pub fn seed(&self) -> u32 {
        self.first.wrapping_add(self.number.wrapping_mul(0x9e37_79b9))
    }
}

// Who or what ended the player's round.
#[derive(Clone, Copy, PartialEq)]
pub enum By {
    Nobody, // he won
    Circle,
    Npc { name: &'static str, level: &'static str, weapon: &'static str },
    Other(End), // a fall, a car, deep water
}

// The end of the player's round.
#[derive(Clone, Copy)]
pub struct Done {
    pub won: bool,
    pub place: u32, // of SEATS; 1: he won
    pub time: f64,  // seconds into the round
    pub by: By,
}

// The round that goes on (Survival::round): one for each life.
pub struct Round {
    pub seed: u32,
    pub town: (i32, i32),
    pub at: [f64; 2], // the middle of the first circle
    pub t: f64,       // seconds since it began
    pub now: Now,
    pub alive: u32,          // of SEATS, the player too
    pub done: Option<Done>,  // the player's round is over
    pub winner: Option<u32>, // the last one standing, once that is decided: PLAYER or a bot's number
    struck: Option<(u32, f64)>, // who hit the player last, and when
    told: f64,                  // seconds since the circle's harm was last made known
}

impl Round {
    pub fn won(&self) -> bool {
        self.done.map_or(false, |d| d.won)
    }

    // A circle of the rule, in the world: its middle and radius.
    pub fn placed(&self, ring: Ring) -> [f64; 3] {
        [self.at[0] + ring.x as f64, self.at[1] + ring.y as f64, ring.r as f64]
    }

    // How far outside the circle a place is; None: it is inside.
    pub fn outside(&self, x: f64, y: f64) -> Option<f64> {
        let c = self.placed(self.now.current);
        let d = ((x - c[0]) * (x - c[0]) + (y - c[1]) * (y - c[1])).sqrt();
        if d > c[2] { Some(d - c[2]) } else { None }
    }

    // As the NPCs know it: who is outside is hurt, and their heads see to it that they go in. (`least` keeps npcs_once from shrinking it
    // further: the rule says how large it is.)
    pub fn zone(&self) -> Circle {
        let c = self.placed(self.now.current);
        Circle { x: c[0], y: c[1], radius: c[2], shrinks: self.now.shrinks as f64, least: c[2], hurts: self.now.harm as f64 }
    }
}

// What lies about out of doors for a round: `places` of them, with a gun and its rounds, and at every third a bandage and something to
// strike with, within `radius` of (x, y), on dry ground out of doors (the arena's too: npccheck).
pub fn scatter(world: &World, loot: &mut Loot, x0: f64, y0: f64, radius: f64, places: usize, dice: &mut Rng) {
    let guns: [ItemId; 8] = [item::PISTOL, item::PISTOL, item::SHOTGUN, item::SMG, item::SMG, item::AK, item::RIFLE, item::MOSIN];
    let mut near = Vec::new();
    let mut lain = 0;
    for _ in 0..4000 {
        if lain >= places {
            return;
        }
        let (a, r) = (dice.next_f32() * TWO_PI, radius * (dice.next_f32() as f64).sqrt());
        let (x, y) = (x0 + cos(a) as f64 * r, y0 + sin(a) as f64 * r);
        let z = world.footing(x, y);
        let (mut fx, mut fy) = (x, y);
        if world.water_over(x, y) > 0.0 || world.inside_building(x, y, z + 10.0, &mut near) || world.collide_circle(&mut fx, &mut fy, 20.0, z, &mut near) {
            continue;
        }
        let gun = guns[(dice.next_u32() % 8) as usize];
        let d = weapon::def(item::def(gun).weapon);
        let mut what = vec![(gun, 1), (d.ammo, d.magazine * 3)];
        if lain % 3 == 0 {
            what.push((item::BANDAGE, 1));
            what.push((if lain % 2 == 0 { item::BAT } else { item::HATCHET }, 1));
        }
        for (k, w) in what.iter().enumerate() {
            let _ = loot.lay(x + 9.0 * k as f64, y, z, Stack { item: w.0, count: w.1 }, Vec::new());
        }
        lain += 1;
    }
}

// The way one looks from (x, y) to the middle.
fn facing(x: f64, y: f64, middle: [f64; 2]) -> f32 {
    atan2(-((middle[0] - x) as f32), -((middle[1] - y) as f32))
}

fn mixed(a: u32, b: i32, c: i32) -> u32 {
    let mut h = a.wrapping_mul(0x9e37_79b1) ^ (b as u32).wrapping_mul(0x85eb_ca77) ^ (c as u32).wrapping_mul(0xc2b2_ae3d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2545_f491);
    h ^ (h >> 16)
}

// A town that a round could be played round, its middle in the world.
#[derive(Clone, Copy)]
struct Candidate {
    tx: i32,
    ty: i32,
    at: [f64; 2],
}

impl Game {
    // Battle royale from here on, the first round's seed `first`. Call before enable_survival, with the mode set, and lay_royale after it.
    pub fn begin_royale(&mut self, first: u32) {
        self.royale = Some(Royale::new(first));
        self.npcs_on = true;
    }

    // The round that goes on.
    pub fn round(&self) -> Option<&Round> {
        self.survival.as_ref().and_then(|s| s.round.as_ref())
    }

    // The villages and towns of the island, in an order of the first seed's own.
    fn royale_towns(&self, first: u32) -> Vec<Candidate> {
        let island = self.world.island as f64;
        let n = if island > 0.0 { (island / TOWN_UNITS) as i32 + 1 } else { 8 };
        let mut out: Vec<Candidate> = Vec::new();
        for ty in -n..(n + 1) {
            for tx in -n..(n + 1) {
                let t = town_at(&self.world.seed, tx, ty);
                if !t.ok || t.class == HAMLET {
                    continue;
                }
                let at = [t.cx as f64 * 960.0, t.cy as f64 * 960.0];
                if island > 0.0 && (at[0] * at[0] + at[1] * at[1]).sqrt() > island - 1.5 * START_R as f64 {
                    continue;
                }
                out.push(Candidate { tx: tx, ty: ty, at: at });
            }
        }
        out.sort_by_key(|c| (mixed(first, c.tx, c.ty), c.tx, c.ty));
        out
    }

    // Is there dry ground with nothing on it, out of doors?
    fn royale_free(&mut self, x: f64, y: f64) -> bool {
        if !self.can_stand(x, y) || self.world.water_over(x, y) > 0.0 {
            return false;
        }
        let z = self.world.footing(x, y);
        let mut near = Vec::new();
        !self.world.inside_building(x, y, z + 10.0, &mut near)
    }

    // Loads the ground round `at` and finds the seats of the ring there. False beside them: too much water, or a seat without free ground.
    fn royale_ground(&mut self, at: [f64; 2], seed: u32) -> (Vec<[f64; 2]>, bool) {
        self.world.stream((at[0] / 1000.0).floor() as i32, (at[1] / 1000.0).floor() as i32, NEAR, 0);
        let mut dry = 0;
        for i in 0..25 {
            let a = i as f32 * 2.399963;
            let r = START_R as f64 * ((i as f64 + 0.5) / 25.0).sqrt();
            let (x, y) = (at[0] + cos(a) as f64 * r, at[1] + sin(a) as f64 * r);
            if self.world.water_over(x, y) <= 0.0 {
                dry += 1;
            }
        }
        let mut good = dry >= LAND;
        let mut dice = Rng::new(mixed(seed, 1, 2) | 1);
        let turn = dice.next_f32() * TWO_PI;
        let mut seats: Vec<[f64; 2]> = Vec::new();
        for k in 0..SEATS {
            let a = turn + k as f32 / SEATS as f32 * TWO_PI;
            let mut found: Option<[f64; 2]> = None;
            // (inward first, and a little to each side: the others are 25 degrees off)
            'look: for step in 0..10 {
                let r = SEAT_R - 120.0 * step as f64;
                for off in [0.0f32, 0.07, -0.07, 0.14, -0.14] {
                    let (x, y) = (at[0] + cos(a + off) as f64 * r, at[1] + sin(a + off) as f64 * r);
                    if self.royale_free(x, y) {
                        found = Some([x, y]);
                        break 'look;
                    }
                }
            }
            good = good && found.is_some();
            seats.push(found.unwrap_or([at[0] + cos(a) as f64 * SEAT_R, at[1] + sin(a) as f64 * SEAT_R]));
        }
        (seats, good)
    }

    // A round: the next town, everybody on its ring with nothing, weapons lying about, the circle at its first stage. Call it once survival is
    // on, at the beginning of a life. False: no town had room for it, and the round is where there was most (or where the player is).
    pub fn lay_royale(&mut self) -> bool {
        let (first, seed, next, last) = match &self.royale {
            Some(r) => (r.first, r.seed(), r.next_town, r.last_town),
            None => return false,
        };
        let towns = self.royale_towns(first);
        let n = towns.len();
        let mut chosen: Option<(Candidate, usize, Vec<[f64; 2]>)> = None;
        let mut good = false;
        for tries in 0..n.min(TRIES) {
            let i = (next + tries) % n;
            let c = towns[i];
            if n > 1 && last == Some((c.tx, c.ty)) {
                continue;
            }
            let (seats, fits) = self.royale_ground(c.at, seed);
            if fits || chosen.is_none() {
                chosen = Some((c, i, seats));
            }
            if fits {
                good = true;
                break;
            }
        }
        let (town, seats) = match chosen {
            Some((c, i, seats)) => {
                if let Some(r) = self.royale.as_mut() {
                    r.next_town = (i + 1) % n;
                    r.last_town = Some((c.tx, c.ty));
                }
                // (a later try may have loaded other ground since)
                self.world.stream((c.at[0] / 1000.0).floor() as i32, (c.at[1] / 1000.0).floor() as i32, NEAR, 0);
                (c, seats)
            }
            None => {
                let at = [self.ch.x, self.ch.y];
                let (seats, _) = self.royale_ground(at, seed);
                (Candidate { tx: 0, ty: 0, at: at }, seats)
            }
        };
        let mine = (mixed(seed, 3, 4) % SEATS) as usize;
        let seat = seats[mine];
        let _ = self.teleport(seat[0], seat[1], facing(seat[0], seat[1], town.at));
        self.world.rooms_keep = ROOMS_KEEP;
        let s = match self.survival.as_mut() {
            Some(s) => s,
            None => return false,
        };
        s.npcs_reset(seed);
        s.loot.ground.clear();
        s.loot.started = true; // nothing lies ready before the player
        s.foes.nobody = true;
        s.npcs.on = true;
        s.npcs.comes.on = false;
        s.npcs.reach = REACH;
        dress(&mut s.bag);
        s.player.x = self.ch.x;
        s.player.y = self.ch.y;
        s.player.z = self.ch.z;
        s.player.yaw = self.ch.yaw;
        s.npcs.was = [self.ch.x, self.ch.y];
        let mix = Mix { shares: SHARES };
        let mut dice = Rng::new(seed.wrapping_mul(7919) | 1);
        for k in 0..seats.len() {
            if k == mine {
                continue;
            }
            let at = seats[k];
            let level = mix.draw(dice.next_f32() as f64);
            let _ = s.npc_spawn(&self.world, Newcomer { role: Role::Fighter, nature: Nature::Hostile, level: level, band: 0, number: 0, at: [at[0], at[1], 0.0], indoors: false, yaw: facing(at[0], at[1], town.at), kit: false });
        }
        scatter(&self.world, &mut s.loot, town.at[0], town.at[1], SCATTER_R, PLACES, &mut dice);
        let round = Round { seed: seed, town: (town.tx, town.ty), at: town.at, t: 0.0, now: royale::at(seed, 0), alive: SEATS, done: None, winner: None, struck: None, told: 1.0 };
        s.npcs.zone = Some(round.zone());
        s.round = Some(round);
        good
    }
}

impl Survival {
    // Somebody's round or blow has met the player: who it was is remembered, for the screen that may follow.
    pub(crate) fn royale_struck(&mut self, by: u32) {
        if self.needs.dead() {
            return;
        }
        if let Some(r) = self.round.as_mut() {
            r.struck = Some((by, r.t));
        }
    }

    // Once a step, after the NPCs and before it is seen whether the player has died.
    pub(crate) fn royale_step(&mut self, dt: f64, world: &mut World) {
        let mut r = match self.round.take() {
            Some(r) => r,
            None => return,
        };
        r.t += dt;
        r.now = royale::at(r.seed, (r.t * 1000.0) as u32);
        let zone = r.zone();
        self.npcs.zone = Some(zone);
        self.royale_sleepers(&r, world, dt);
        let bots = self.npcs.alive() as u32;
        if r.done.is_none() {
            let mut circle = false;
            // (with nobody else left the round is his, and the circle does him no more harm)
            if bots > 0 && !self.needs.dead() && r.outside(self.player.x, self.player.y).is_some() {
                let harm = zone.hurts * dt;
                self.needs.hurt(harm);
                r.told += dt;
                if self.needs.dead() {
                    self.needs.end = End::Killed;
                    circle = true;
                }
                if r.told >= 1.0 || circle {
                    r.told = 0.0;
                    let (x, y, z) = (self.player.x, self.player.y, self.player.z);
                    self.event(EventKind::Hurt, x, y, z, zone.hurts);
                }
            } else {
                r.told = 1.0;
            }
            if bots > 0 && self.needs.dead() {
                let by = if circle { By::Circle } else { self.royale_by(&r) };
                r.done = Some(Done { won: false, place: bots + 1, time: r.t, by: by });
            } else if bots == 0 {
                // (also when he falls in the very step in which the last of the others does: the tie goes to him)
                r.done = Some(Done { won: true, place: 1, time: r.t, by: By::Nobody });
                r.winner = Some(PLAYER);
            }
        }
        if r.won() {
            // what is still in the air kills no winner
            if self.needs.dead() {
                self.needs.health = 1.0;
                self.needs.end = End::Alive;
            }
            self.needs.bleeding = 0;
        } else if r.done.is_some() && r.winner.is_none() && bots <= 1 {
            r.winner = self.npcs.list.iter().find(|n| !n.dead).map(|n| n.id);
            // (the last ones bled to death in one step: the one who fell last, of those the lowest number)
            if r.winner.is_none() {
                let mut best: Option<(f64, u32)> = None;
                for n in self.npcs.list.iter() {
                    if best.map_or(true, |b| n.down < b.0 || n.down == b.0 && n.id < b.1) {
                        best = Some((n.down, n.id));
                    }
                }
                r.winner = best.map(|b| b.1);
            }
        }
        r.alive = bots + if r.done.map_or(false, |d| !d.won) { 0 } else { 1 };
        self.round = Some(r);
    }

    // The circle hurts the awake in their own step (survive_npcs.rs, npc_needs). Who sleeps, for want of loaded ground or behind a shut
    // door, is hurt here, so that a round always ends.
    fn royale_sleepers(&mut self, r: &Round, world: &World, dt: f64) {
        for i in 0..self.npcs.list.len() {
            let mut n = std::mem::replace(&mut self.npcs.list[i], Npc::nobody());
            let p = n.place();
            if !n.dead && r.outside(p[0], p[1]).is_some() && !self.npc_awake(world, &n) && !(r.done.is_some() && self.npcs.alive() == 0) {
                n.needs.health = (n.needs.health - r.now.harm as f64 * dt).max(0.0);
                if n.needs.health <= 0.0 {
                    n.needs.end = End::Killed;
                    self.npc_dies(&mut n, 0);
                }
            }
            self.npcs.list[i] = n;
        }
    }

    // What killed the player, when it was not the circle.
    fn royale_by(&self, r: &Round) -> By {
        let end = self.needs.end;
        if let Some((id, when)) = r.struck {
            let lately = if end == End::Bleeding { BLEED_CLOT * 3.0 } else { 1.0 };
            if (end == End::Killed || end == End::Bleeding) && r.t - when < lately {
                if let Some(i) = self.npcs.at(id) {
                    let n = &self.npcs.list[i];
                    return By::Npc { name: npc::GIVEN[n.name as usize % npc::GIVEN.len()], level: n.level.name(), weapon: weapon::def(n.hands.weapon).name };
                }
            }
        }
        By::Other(end)
    }
}
