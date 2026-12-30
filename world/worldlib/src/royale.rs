// royale - a round of last one standing, alone against bots (docs/design/modes.md, "Battle Royale, alone against bots"; the mode: survival's
// ROYALE). Every round has a small island of its own, made from its seed: a town in the middle and country round it. Twenty fly over it with
// nothing, the player and bots of mixed levels, and jump where they like (airdrop.rs); weapons lie about and in the houses; a circle closes in
// stages (survival::royale, which says where it is) and hurts who is outside; the last one alive wins. Enter after that, or after death, begins
// the next round on another island. No zombies, no strangers, no raids.
//
// Two halves. Game: begin_royale and lay_royale, which make the island, load all of it (so that every bot walks and fights wherever the player
// is: a chunk stays until another needs its slot, and World::rmax has to be VIEW) and put everybody and everything there.
// Survival: royale_step, once a step after the NPCs, which moves the circle, hurts the player outside and says who is left. All of it is
// decided by the seeds and the input.

use fang::math::{cos, sin, TWO_PI};
use fang::rng::Rng;
use survival::bag::Stack;
use survival::item::{self, ItemId};
use survival::needs::{End, BLEED_CLOT};
use survival::npc::{self, Mix, Nature, Role};
use survival::royale::{self, Now, Ring, SEATS, STAGES, START_R};
use survival::weapon;
use worldgen::edits::Edits;
use worldgen::hash::Seed;
use worldgen::island;

use crate::airdrop::{Air, Line};
use crate::character::Boom;
use crate::flight::GU;
use crate::game::Game;
use crate::survive::{EventKind, Survival};
use crate::survive_loot::Loot;
use crate::survive_npcs::{dress, Circle, Newcomer, Next, Npc, PLAYER};
use crate::world::World;

pub const RADIUS: u32 = 40000;      // the island's, as island.rs has it: 1.2 km. (Below island::MIN_RADIUS, which is what one may ask for.)
pub const VIEW: i32 = 64;           // World::with_max: the slots have room for all of the island beside the longest view from its shore
pub const NAMED: usize = 1000;      // World::seed_idx of the first round's island (game::seed_name)
const LAND: (f64, f64) = (1.9, 3.7); // how much of it there may be, square kilometres,
const REACH: f64 = 1130.0;          // and how far it may go from its middle, metres
const NAMES: u32 = 60;              // islands looked at before the last is taken
const NEAR: i32 = 7;                // chunks to each side of the town's middle that are loaded with everything
const ROOMS_KEEP: i32 = 14;         // chunks: a house that has opened stays open this far off, so that nobody is shut in one
const TOWN: f64 = 260.0;            // metres round the middle: where most come down,
const TOWN_SHARE: f32 = 0.6;        // this many of them
const WIDE: f64 = 450.0;            // metres from the aeroplane's line: the others
const APART: f64 = 30.0;            // metres between two places to land
const NOTICE: f64 = 3000.0;         // game units: zombies nearer than this to anybody look and listen; as far as a rifle calls them (Mode::gunfire)
const FOLLOW: [usize; STAGES as usize] = [0, 70, 45, 28, 20]; // zombies that a stage's next circle draws to itself, with those that are there already:
const FOLLOW_FROM: f64 = 250.0;     // from so many metres outside it, while the last one still stands and while it closes,
const FOLLOW_ONE_IN: u32 = 12;      // one of so many of them each second
const PLACES: usize = 48;           // weapons that lie out of doors in the town; the most are in the houses (survival::loot::round_room)
const COUNTRY: usize = 90;          // and over the whole island
const SHARES: [f64; 4] = [0.35, 0.35, 0.2, 0.1]; // rookies, regulars, veterans, elites (as tools/npc-arena.sh royale)

// What goes on from round to round (Game::royale).
pub struct Royale {
    pub first: u32,  // the seed of the first round
    pub number: u32, // rounds begun before this one
}

impl Royale {
    pub fn new(first: u32) -> Royale {
        Royale { first: first, number: 0 }
    }

    // Where in its island's weather the round that goes on begins: a second of the first day.
    pub fn weather_from(&self) -> f64 {
        (mixed(self.seed(), 3, 11) % 86400) as f64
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
    Zombies,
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
    pub island: u32,  // which one: its name is made of this
    pub at: [f64; 2], // the middle of the first circle
    pub t: f64,       // seconds since it began
    pub line: Line,   // the aeroplane's,
    pub aboard: bool, // and whether the player is still in it
    rings: u32,       // the seed of the circles, which end on dry land
    pub now: Now,
    pub alive: u32,          // of SEATS, the player too
    pub done: Option<Done>,  // the player's round is over
    pub winner: Option<u32>, // the last one standing, once that is decided: PLAYER or a bot's number
    struck: Option<(u32, f64)>, // who hit the player last, and when
    bitten: Option<f64>,        // and when a zombie did
    told: f64,                  // seconds since the circle's harm was last made known
}

impl Round {
    pub fn won(&self) -> bool {
        self.done.map_or(false, |d| d.won)
    }

    // Seconds until everybody has come down and the circle's clock begins; 0: it runs.
    pub fn drops(&self) -> f64 {
        (self.line.down() - self.t).max(0.0)
    }

    fn clock(&self) -> u32 {
        ((self.t - self.line.down()).max(0.0) * 1000.0) as u32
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
        let (c, n) = (self.placed(self.now.current), self.placed(self.now.next));
        let left = if self.now.closing { 0.0 } else { self.drops() + self.now.left as f64 / 1000.0 };
        Circle { x: c[0], y: c[1], radius: c[2], shrinks: self.now.shrinks as f64, least: c[2], hurts: self.now.harm as f64, next: Some(Next { x: n[0], y: n[1], radius: n[2], left: left }) }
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
        if !world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
            continue;
        }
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

fn mixed(a: u32, b: i32, c: i32) -> u32 {
    let mut h = a.wrapping_mul(0x9e37_79b1) ^ (b as u32).wrapping_mul(0x85eb_ca77) ^ (c as u32).wrapping_mul(0xc2b2_ae3d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2545_f491);
    h ^ (h >> 16)
}

fn island_name(number: u32) -> String {
    format!("round-{}", number)
}

// How much land an island has (square kilometres) and how far it goes from its middle (metres).
pub fn island_size(seed: &Seed) -> (f64, f64) {
    const EACH: f64 = 1000.0;
    let n = (seed.island as f64 * 1.1 / EACH) as i32;
    let (mut land, mut far) = (0.0, 0.0f64);
    for j in -n..(n + 1) {
        for i in -n..(n + 1) {
            let (x, y) = (i as f64 * EACH, j as f64 * EACH);
            // (no islet: they lie farther out)
            if (x * x + y * y).sqrt() < seed.island as f64 * 1.1 && island::on_land(seed, x, y, 0.0) {
                land += (EACH / GU) * (EACH / GU) / 1.0e6;
                far = far.max((x * x + y * y).sqrt() / GU);
            }
        }
    }
    (land, far)
}

// The number of the island of a round: the first of the seed's own that is neither too small nor too large.
fn island_of(seed: u32) -> u32 {
    let mut number = 0;
    for k in 0..NAMES {
        number = mixed(seed, k as i32, 77) % 1_000_000_000;
        let mut s = Seed::new(&island_name(number));
        s.island = RADIUS;
        let (land, far) = island_size(&s);
        if land >= LAND.0 && land <= LAND.1 && far <= REACH {
            break;
        }
    }
    number
}

// A seed for the circles by which they stay mostly on land and end on a dry place.
fn rings_of(world: &World, seed: u32) -> u32 {
    let mut salt = seed;
    'salt: for k in 0..400 {
        salt = mixed(seed, k, 5);
        let mut last = royale::FIRST;
        for stage in 0..STAGES {
            last = royale::inner(salt, stage, last);
            let (x, y, r) = (last.x as f64, last.y as f64, last.r as f64);
            let mut dry = 0;
            for i in 0..25 {
                let a = i as f32 * 2.399963;
                let d = r * ((i as f64 + 0.5) / 25.0).sqrt();
                let (px, py) = (x + cos(a) as f64 * d, y + sin(a) as f64 * d);
                if island::on_land(&world.seed, px, py, 200.0) && (stage == 0 || world.water_over(px, py) <= 0.0) {
                    dry += 1;
                }
            }
            if dry < if stage == 0 { 16 } else { 22 } {
                continue 'salt;
            }
        }
        break;
    }
    salt
}

impl Game {
    // Battle royale from here on, the first round's seed `first`. Call before enable_survival, with the mode set, and lay_royale after it.
    pub fn begin_royale(&mut self, first: u32) {
        self.royale = Some(Royale::new(first));
        self.npcs_on = true;
        self.royale_island();
    }

    // The round that goes on.
    pub fn round(&self) -> Option<&Round> {
        self.survival.as_ref().and_then(|s| s.round.as_ref())
    }

    // The island of the round that comes; lay_royale loads all of it. Nobody may be in anything.
    pub(crate) fn royale_island(&mut self) {
        let (seed, number) = match &self.royale {
            Some(r) => (r.seed(), r.number),
            None => return,
        };
        self.dive = None;
        self.landed = None;
        self.world.island = RADIUS;
        // (a round finds everything standing. What was broken in the last one is filed under that one's island, and as long as it is, nothing breaks on another)
        self.world.raise_ruins(true);
        if !self.world.edits.is_empty() {
            self.world.set_edits(Edits::none());
        }
        self.world.set_seed(&island_name(island_of(seed)), NAMED + number as usize % 1_000_000);
        self.world.rooms_keep = ROOMS_KEEP;
        self.world.stream(0, 0, NEAR, 0);
        self.char_mode = true;
        self.cam.x = 0.0;
        self.cam.y = 0.0;
        self.ch.place(0.0, 0.0, 0.0);
        self.ch.ground(&self.world);
        self.snap = true;
        if let Some(f) = self.flight.as_mut() {
            f.begin(0.0, 0.0);
        }
        if let Some(t) = self.traffic.as_mut() {
            t.reset();
        }
    }

    // Is there dry ground with nothing on it, out of doors?
    fn royale_free(&mut self, x: f64, y: f64) -> bool {
        if !self.world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) || !self.can_stand(x, y) || self.world.water_over(x, y) > 0.0 {
            return false;
        }
        let z = self.world.footing(x, y);
        let mut near = Vec::new();
        !self.world.inside_building(x, y, z + 10.0, &mut near)
    }

    // Where the bots mean to land, and when each jumps for it: most in the town, the others anywhere near the aeroplane's way.
    // Picks the best of up to 6 free spots near scattered ground guns so bots don't drop empty-handed in open fields.
    fn royale_landings(&mut self, line: &Line, guns: &[[f64; 2]], dice: &mut Rng) -> Vec<([f64; 2], f64)> {
        let mut out: Vec<([f64; 2], f64)> = Vec::new();
        while out.len() < SEATS as usize - 1 {
            let town = dice.next_f32() < TOWN_SHARE;
            let mut to = [0.0, 0.0];
            let mut best_score: f64 = 1.0e18;
            let mut found = 0;
            for tries in 0..200 {
                let (a, r) = (dice.next_f32() * TWO_PI, (if town { TOWN } else { REACH }) * GU * (dice.next_f32() as f64).sqrt());
                let cand = [cos(a) as f64 * r, sin(a) as f64 * r];
                let (when, off) = line.beside(cand[0], cand[1]);
                let near = |p: &([f64; 2], f64)| (p.0[0] - cand[0]).powi(2) + (p.0[1] - cand[1]).powi(2) < (APART * GU) * (APART * GU);
                if when > line.opens && when < line.shuts && (town || off < WIDE * GU) && (tries > 150 || !out.iter().any(near)) && self.royale_free(cand[0], cand[1]) {
                    let mut nearest = 200.0 * GU;
                    for g in guns.iter() {
                        let d = ((g[0] - cand[0]).powi(2) + (g[1] - cand[1]).powi(2)).sqrt();
                        if d < nearest {
                            nearest = d;
                        }
                    }
                    if found == 0 || nearest < best_score {
                        best_score = nearest;
                        to = cand;
                    }
                    found += 1;
                    if found >= 6 || tries > 150 {
                        break;
                    }
                }
            }
            // (out a little before it: the aeroplane's speed carries one on)
            let when = (line.beside(to[0], to[1]).0 - 2.0 - 2.0 * dice.next_f32() as f64).max(line.opens).min(line.shuts);
            out.push((to, when));
        }
        out
    }

    // A round: everybody in the aeroplane with nothing, weapons lying about, the circle round the whole island. Call it once survival is on,
    // at the beginning of a life, on the island that royale_island made.
    pub fn lay_royale(&mut self) -> bool {
        let seed = match &self.royale {
            Some(r) => r.seed(),
            None => return false,
        };
        self.world.load_island(); // (here, since what a new game sets up in between drops the chunks)
        let mut dice = Rng::new(seed.wrapping_mul(7919) | 1);
        let line = Line::over(&self.world, &mut dice);
        let rings = rings_of(&self.world, seed);
        let p = line.at(0.0);
        self.ch.place(p[0], p[1], line.yaw());
        self.ch.z = p[2];
        self.boom = Boom::new(line.yaw());
        let guns: Vec<[f64; 2]> = {
            let s = match self.survival.as_mut() {
                Some(s) => s,
                None => return false,
            };
            s.npcs_reset(seed);
            s.loot.ground.clear();
            s.loot.started = true; // nothing lies ready before the player
            s.foes.nobody = s.mode.residents <= 0.0;
            if !s.foes.nobody {
                s.foes_everywhere(&self.world, s.mode.residents);
                s.foes.notice = NOTICE;
            }
            s.npcs.on = true;
            s.npcs.comes.on = false;
            s.npcs.reach = 8.0 * START_R as f64; // everybody is awake, wherever the player is
            dress(&mut s.bag);
            s.player.x = self.ch.x;
            s.player.y = self.ch.y;
            s.player.z = self.ch.z;
            s.player.yaw = self.ch.yaw;
            s.npcs.was = [self.ch.x, self.ch.y];
            scatter(&self.world, &mut s.loot, 0.0, 0.0, TOWN * GU, PLACES, &mut dice);
            scatter(&self.world, &mut s.loot, 0.0, 0.0, REACH * GU, COUNTRY, &mut dice);
            s.loot.ground.iter().filter(|g| weapon::def(item::def(g.stack.item).weapon).gun).map(|g| [g.x, g.y]).collect()
        };
        let landings = self.royale_landings(&line, &guns, &mut dice);
        let s = match self.survival.as_mut() {
            Some(s) => s,
            None => return false,
        };
        let mix = Mix { shares: SHARES };
        for (to, when) in landings.iter() {
            let level = mix.draw(dice.next_f32() as f64);
            let id = s.npc_spawn(&self.world, Newcomer { role: Role::Fighter, nature: Nature::Hostile, level: level, band: 0, number: 0, at: [to[0], to[1], 0.0], indoors: false, yaw: line.yaw(), kit: false });
            if let Some(i) = s.npcs.at(id) {
                let n = &mut s.npcs.list[i];
                n.air = Air::Aboard { at: *when, to: *to };
                n.put(p, line.yaw());
                n.before = n.feet;
            }
        }
        let round = Round { seed: seed, island: island_of(seed), at: [0.0, 0.0], t: 0.0, line: line, aboard: true, rings: rings, now: royale::at(rings, 0), alive: SEATS, done: None, winner: None, struck: None, bitten: None, told: 1.0 };
        s.npcs.zone = Some(round.zone());
        s.round = Some(round);
        true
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

    // The same of a zombie's teeth.
    pub(crate) fn royale_bitten(&mut self) {
        if let Some(r) = self.round.as_mut() {
            r.bitten = Some(r.t);
        }
    }

    // Once a step, after the NPCs and before it is seen whether the player has died.
    pub(crate) fn royale_step(&mut self, dt: f64, world: &mut World) {
        let mut r = match self.round.take() {
            Some(r) => r,
            None => return,
        };
        r.t += dt;
        r.now = royale::at(r.rings, r.clock());
        for l in self.npcs.cloths.iter_mut() {
            l.1 += dt as f32;
        }
        self.npcs.cloths.retain(|l| l.1 < crate::chute::LIES);
        let zone = r.zone();
        self.npcs.zone = Some(zone);
        self.royale_sleepers(&r, world, dt);
        if self.foes.all_up && r.drops() <= 0.0 && r.t.floor() > (r.t - dt).floor() {
            // the dead go where the living go: else the last circles would be the quietest
            let enough = FOLLOW[(r.now.stage as usize).min(FOLLOW.len() - 1)];
            self.foes_follow(r.placed(r.now.next), FOLLOW_FROM * GU, enough, FOLLOW_ONE_IN);
        }
        let bots = self.npcs.alive() as u32;
        if r.done.is_none() {
            let mut circle = false;
            // (with nobody else left the round is his, and the circle does him no more harm)
            if bots > 0 && !self.needs.dead() && !self.diving && r.outside(self.player.x, self.player.y).is_some() {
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
            if !n.dead && n.air == Air::No && r.outside(p[0], p[1]).is_some() && !self.npc_awake(world, &n) && !(r.done.is_some() && self.npcs.alive() == 0) {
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
        let lately = if end == End::Bleeding { BLEED_CLOT * 3.0 } else { 1.0 };
        let bitten = r.bitten.filter(|when| (end == End::Killed || end == End::Bleeding) && r.t - when < lately);
        if bitten.map_or(false, |when| r.struck.map_or(true, |s| s.1 < when)) {
            return By::Zombies;
        }
        if let Some((id, when)) = r.struck {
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
