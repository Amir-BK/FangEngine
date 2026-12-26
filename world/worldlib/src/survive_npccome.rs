// survive_npccome - who comes and goes of the NPCs (docs/design/npcs.md, "In the game"): the strangers that live on the island, the raids (bands of bandits
// that look for the player, where the mode has it so), and the console's `npc`.
//
// Strangers belong to a chunk, by the world's seed: when the player comes near one that has some, they are put there, out of his sight. Whoever is far off
// stands still (Survival::npc_awake). There are never more than MOST: the farthest of those who sleep are forgotten when others come nearer by. Where nobody has
// been near for long, somebody comes by (Mode::company). Nobody comes or goes where the player can see it, and nobody is kept over a saved game. Owner: the NPC
// slice.

use fang::math::{cos, sin, PI, TWO_PI};
use fang::rng::Rng;
use survival::npc::{self, Mix, Nature, Role, GIVEN};
use survival::npcio::{LAST_SEEN, POST};
use worldgen::hash::hash2;

use crate::fingerprint::Mix as Print;
use crate::npcshow::DRAWN;
use crate::survive::{Aim, EventKind, Step, Survival};
use crate::survive_npcs::{Newcomer, Npc, Spot, PLAYER};
use crate::world::World;

const EVERY: f64 = 0.7; // seconds between two looks at the chunks round the player
const AROUND: i32 = 5; // chunks to each side
const NOT_NEARER: f64 = 1700.0; // units: nobody turns up closer than this
const QUIET: f64 = 90.0; // the first seconds of a life
const WILD: f64 = 1.0 / 260.0; // how many of the chunks without a house have somebody,
const TOWN: f64 = 1.0 / 60.0; // and of those with one
const AGAIN: f64 = 1800.0; // seconds until a chunk that has had its strangers may have others
pub const MOST: usize = 24; // NPCs at a time, the dead too
const GROUP: usize = 5; // the largest that comes at once
const TRIES: usize = 5;
const COMPANY: f64 = 2400.0; // units: somebody so near is company
const COMES_FROM: f64 = 700.0; // or up to so much farther than NOT_NEARER they set out who come by,
const COMES_PAST: f64 = 450.0; // and so near the player, to each side, they come at first

const RAID_FIRST: f64 = 900.0; // seconds into a life
const RAID_WAIT: f64 = 600.0; // and between two, or up to RAID_SPREAD more
const RAID_SPREAD: f64 = 420.0;
const RAID_FROM: f64 = 2300.0; // units from the player they set out,
const RAID_FARTHER: f64 = 800.0; // or up to so much farther
const RAID_LOOKS: f64 = 260.0; // seconds they look for him before they go home,
const RAID_GONE: f64 = 2600.0; // and this far off they are gone
const RAID_ERROR: f64 = 260.0; // units: they do not know exactly where he is

pub struct Comings {
    pub on: bool, // strangers and raids come by themselves (Npcs::on alone: only whom somebody puts there)
    asked: Vec<Newcomer>, // by the console, to be placed at the next step before the player
    had: Vec<(i32, i32, f64)>, // chunks whose strangers have come, and when
    lone: f64, // seconds since somebody was near the player
    pub age: f64, // seconds of this life
    look_t: f64,
    raid_in: f64, // seconds until the next
    pub raid: Option<Raid>,
    pub raids: u32, // that have come
    rng: Rng,
}

// A band that looks for the player.
#[derive(Clone, Copy)]
pub struct Raid {
    pub band: u32,
    pub left: f64, // seconds until they give it up
}

impl Comings {
    pub fn new(seed: u32) -> Comings {
        Comings { on: true, asked: Vec::new(), had: Vec::new(), lone: 0.0, age: 0.0, look_t: 0.0, raid_in: RAID_FIRST, raid: None, raids: 0, rng: Rng::new(seed | 1) }
    }

    pub(crate) fn mix(&self, m: &mut Print) {
        m.word(self.rng.state as u64);
        m.int(self.had.len() as i64);
        m.long(self.lone);
        m.long(self.raid_in);
    }
}

// Who lives in a chunk: role, nature and how many; None: nobody. `turn`: how often it has been asked before.
pub fn lives(seed: u32, cx: i32, cy: i32, turn: i32, houses: bool, share: f64) -> Option<(Role, Nature, usize)> {
    let salt = (seed as i32) ^ 0x4e50_4353 ^ turn.wrapping_mul(7919);
    if hash2(cx, cy, salt) >= if houses { TOWN } else { WILD } * share {
        return None;
    }
    Some(kind(houses, hash2(cx, cy, salt ^ 1), hash2(cx, cy, salt ^ 2), hash2(cx, cy, salt ^ 3)))
}

const TOWN_BANDITS: f64 = 0.80; // from there on `who` is a bandit where houses are,
const WILD_BANDITS: f64 = 0.55; // and elsewhere

// Role, nature and how many of a group, by three draws of 0 to 1.
fn kind(houses: bool, who: f64, how: f64, many: f64) -> (Role, Nature, usize) {
    let scavenger = if how < 0.2 { Nature::Friendly } else if how < 0.85 { Nature::Wary } else { Nature::Hostile };
    let builder = if how < 0.65 { Nature::Friendly } else { Nature::Wary };
    if houses {
        if who < 0.42 {
            (Role::Scavenger, scavenger, 1)
        } else if who < 0.58 {
            (Role::Scavenger, scavenger, 2)
        } else if who < TOWN_BANDITS {
            (Role::Builder, builder, 1 + (many * 1.6) as usize)
        } else {
            (Role::Bandit, Nature::Hostile, 2 + (many * 2.0) as usize)
        }
    } else if who < 0.40 {
        (Role::Scavenger, scavenger, 1)
    } else if who < WILD_BANDITS {
        (Role::Scavenger, scavenger, 2)
    } else {
        (Role::Bandit, Nature::Hostile, 2 + (many * 3.0) as usize)
    }
}

pub const SHAPES: &str = "npc scavenger|builder|bandit|fighter [LEVEL or rookie:3,elite:1] [friendly|wary|hostile] [COUNT]; npc raid, list, clear, watch, tune LEVEL NAME VALUE";

impl Survival {
    // Once a frame.
    pub(crate) fn npcs_come(&mut self, s: &Step, world: &World) {
        if self.npcs.comes.asked.len() > 0 {
            self.npcs_asked(world);
        }
        if !self.npcs.comes.on || self.dead {
            return;
        }
        self.npcs.comes.age += s.dt;
        self.raid_step(s, world);
        self.npcs.comes.look_t -= s.dt;
        if self.npcs.comes.look_t <= 0.0 {
            self.npcs.comes.look_t = EVERY;
            self.npcs_forget(s, world);
            // (nobody lives on the test map: only who is called comes)
            if self.npcs.comes.age > QUIET && !self.foes.nobody {
                self.strangers(s, world);
                self.company(s, world);
            }
        }
    }

    // The console's: before the player, each group together, where they are seen.
    fn npcs_asked(&mut self, world: &World) {
        let asked = std::mem::replace(&mut self.npcs.comes.asked, Vec::new());
        let mut at = [0.0; 2];
        let mut first = 0;
        for k in 0..asked.len() {
            let mut c = asked[k];
            if k == 0 || c.band != asked[k - 1].band || c.nature != asked[k - 1].nature {
                at = self.before_player(world, if c.nature == Nature::Hostile { 900.0 } else { 220.0 });
                first = k;
            }
            let spot = self.beside(world, at, k - first);
            c.at = [spot[0], spot[1], self.player.z];
            c.yaw = self.gaze + PI;
            self.npc_spawn(world, c);
        }
    }

    // A place on open ground that the player sees, about `far` off: ahead if there is one, else a little to the side, else nearer.
    fn before_player(&mut self, world: &World, far: f64) -> [f64; 2] {
        let eye = [self.player.x, self.player.y, self.player.z + 55.0];
        for share in [1.0, 0.75, 0.55, 0.4, 0.28, 0.2] {
            for turn in [0.0, 0.12, -0.12, 0.25, -0.25, 0.4, -0.4, 0.6, -0.6, 0.9, -0.9] {
                let yaw = self.gaze + turn;
                let (x, y) = (eye[0] - sin(yaw) as f64 * far * share, eye[1] - cos(yaw) as f64 * far * share);
                if !self.stands_free(world, x, y, 30.0) {
                    continue;
                }
                if world.sight_blocked(eye, [x, y, world.footing(x, y) + 45.0], &mut self.scratch).is_none() {
                    return [x, y];
                }
            }
        }
        [eye[0] - sin(self.gaze) as f64 * 90.0, eye[1] - cos(self.gaze) as f64 * 90.0]
    }

    // Is there dry ground with nothing on it, outdoors?
    fn stands_free(&mut self, world: &World, x: f64, y: f64, room: f64) -> bool {
        if !world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
            return false;
        }
        let z = world.footing(x, y);
        let (mut cx, mut cy) = (x, y);
        z >= world.water(x, y) && !world.inside_building(x, y, z + 10.0, &mut self.scratch) && !world.collide_circle(&mut cx, &mut cy, room, z, &mut self.scratch)
    }

    // Where number `k` of a group stands round the first of it.
    fn beside(&mut self, world: &World, at: [f64; 2], k: usize) -> [f64; 2] {
        for t in 0..6 {
            if k == 0 {
                break;
            }
            let a = (k as f32) * 2.1 + (t as f32) * 0.9;
            let r = 55.0 + 18.0 * (k / 3) as f64;
            let (x, y) = (at[0] + r * cos(a) as f64, at[1] + r * sin(a) as f64);
            if self.stands_free(world, x, y, 14.0) {
                return [x, y];
            }
        }
        at
    }

    // How far somebody is from the player, and whether nobody would see it if he were gone.
    fn may_go(&mut self, world: &World, aim: &Aim, k: usize) -> (f64, bool) {
        let p = self.npcs.list[k].place();
        let (ux, uy) = (p[0] - self.player.x, p[1] - self.player.y);
        let d = (ux * ux + uy * uy).sqrt();
        (d, d > DRAWN || !self.in_view(world, aim, p[0], p[1], p[2]))
    }

    // Who may be forgotten to make room: who sleeps and is not seen; how far off, and who. Empty as long as there is room for everybody.
    fn sleepers(&mut self, world: &World, aim: &Aim) -> Vec<(f64, u32)> {
        let mut may = Vec::new();
        if self.npcs.list.len() + GROUP > MOST {
            for k in 0..self.npcs.list.len() {
                let (d, unseen) = self.may_go(world, aim, k);
                if unseen && d > self.npcs.reach {
                    may.push((d, self.npcs.list[k].id));
                }
            }
        }
        may
    }

    // Room for `count` more, `off` units from the player: the farthest of `may` make way, if they are farther off than that. False: there is none, and nobody went.
    fn room_for(&mut self, may: &[(f64, u32)], count: usize, off: f64) -> bool {
        let need = (self.npcs.list.len() + count).saturating_sub(MOST);
        if may.iter().filter(|m| m.0 > off).count() < need {
            return false;
        }
        for _ in 0..need {
            let mut far = (0.0, 0);
            for m in may.iter() {
                if m.0 > far.0 && self.npcs.list.iter().any(|n| n.id == m.1) {
                    far = *m;
                }
            }
            self.npcs.list.retain(|n| n.id != far.1);
        }
        true
    }

    // Too many (the console asks nobody whether there is room).
    fn npcs_forget(&mut self, s: &Step, world: &World) {
        if self.npcs.list.len() > MOST {
            let may = self.sleepers(world, &s.aim);
            self.room_for(&may, 0, 0.0);
        }
        let now = self.npcs.comes.age;
        // (after half an hour others may have moved in)
        self.npcs.comes.had.retain(|h| now - h.2 < AGAIN * 8.0);
    }

    fn strangers(&mut self, s: &Step, world: &World) {
        let (px, py) = ((self.player.x / 1000.0).floor() as i32, (self.player.y / 1000.0).floor() as i32);
        let share = self.mode.strangers;
        let may = self.sleepers(world, &s.aim);
        for dy in -AROUND..AROUND + 1 {
            for dx in -AROUND..AROUND + 1 {
                let (cx, cy) = (px + dx, py + dy);
                let slot = match world.get(cx, cy) {
                    Some(i) => i,
                    None => continue,
                };
                let mut turn = 0;
                let mut lately = false;
                for h in self.npcs.comes.had.iter() {
                    if h.0 == cx && h.1 == cy {
                        turn += 1;
                        lately = lately || self.npcs.comes.age - h.2 < AGAIN;
                    }
                }
                if lately {
                    continue;
                }
                let (role, nature, count) = match lives(self.seed, cx, cy, turn, world.slots[slot].lots.len() > 0, share) {
                    Some(l) => l,
                    None => continue,
                };
                for _ in 0..TRIES {
                    let x = (cx as f64 + 0.1 + 0.8 * self.npcs.comes.rng.next_f32() as f64) * 1000.0;
                    let y = (cy as f64 + 0.1 + 0.8 * self.npcs.comes.rng.next_f32() as f64) * 1000.0;
                    let (ux, uy) = (x - self.player.x, y - self.player.y);
                    let off = (ux * ux + uy * uy).sqrt();
                    if off < NOT_NEARER || !self.arrival_ok(world, &s.aim, x, y, 14.0) || !self.room_for(&may, count, off) {
                        continue;
                    }
                    self.npc_group(world, role, nature, count, [x, y]);
                    let now = self.npcs.comes.age;
                    self.npcs.comes.had.push((cx, cy, now));
                    return; // (one group in a look)
                }
            }
        }
    }

    // Nobody has been near for long: somebody comes by, from out of sight. Before the first raid is due it is no bandit.
    fn company(&mut self, s: &Step, world: &World) {
        let me = self.player;
        let near = self.npcs.list.iter().any(|n| {
            let p = n.place();
            !n.dead && (p[0] - me.x) * (p[0] - me.x) + (p[1] - me.y) * (p[1] - me.y) < COMPANY * COMPANY
        });
        self.npcs.comes.lone = if near { 0.0 } else { self.npcs.comes.lone + EVERY };
        if self.mode.company <= 0.0 || self.npcs.comes.lone < self.mode.company {
            return;
        }
        for _ in 0..TRIES {
            let turn = self.npcs.comes.rng.next_f32() * TWO_PI;
            let far = NOT_NEARER + COMES_FROM * self.npcs.comes.rng.next_f32() as f64;
            let (x, y) = (me.x + cos(turn) as f64 * far, me.y + sin(turn) as f64 * far);
            let slot = match world.get((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
                Some(i) => i,
                None => continue,
            };
            if !self.arrival_ok(world, &s.aim, x, y, 14.0) {
                continue;
            }
            let houses = world.slots[slot].lots.len() > 0;
            let mut who = self.npcs.comes.rng.next_f32() as f64;
            if self.npcs.comes.age < RAID_FIRST {
                who *= if houses { TOWN_BANDITS } else { WILD_BANDITS };
            }
            let (role, nature, count) = kind(houses, who, self.npcs.comes.rng.next_f32() as f64, self.npcs.comes.rng.next_f32() as f64);
            let may = self.sleepers(world, &s.aim);
            if !self.room_for(&may, count, far) {
                return;
            }
            let from = self.npcs.list.len();
            self.npc_group(world, role, nature, count, [x, y]);
            let (a, b) = (self.npcs.comes.rng.next_f32() as f64 - 0.5, self.npcs.comes.rng.next_f32() as f64 - 0.5);
            let at = [me.x + a * 2.0 * COMES_PAST, me.y + b * 2.0 * COMES_PAST, me.z];
            // (a builder looks for a house where it is)
            for n in self.npcs.list[from..].iter_mut().filter(|n| n.role != Role::Builder) {
                n.eyes.sent = Some(Spot { what: POST, id: n.id, at: at, worth: 0.5, side: 0 });
            }
            self.npcs.comes.lone = 0.0;
            return;
        }
    }

    // A group of one kind round a place; its levels by the nights the player has lived through (npc::of_group). Their band, 0 for one alone.
    fn npc_group(&mut self, world: &World, role: Role, nature: Nature, count: usize, at: [f64; 2]) -> u32 {
        let nights = self.night.lived;
        let band = if count > 1 { self.npcs.next_band } else { 0 };
        if band != 0 {
            self.npcs.next_band += 1;
        }
        let yaw = self.npcs.comes.rng.next_f32() * TWO_PI;
        for k in 0..count {
            let level = npc::of_group(nights, k, count, self.npcs.comes.rng.next_f32() as f64);
            let spot = self.beside(world, at, k);
            self.npc_spawn(world, Newcomer { role: role, nature: nature, level: level, band: band, number: k as u8, at: [spot[0], spot[1], 0.0], indoors: false, yaw: yaw, kit: true });
        }
        band
    }

    // The bands that look for the player.
    fn raid_step(&mut self, s: &Step, world: &World) {
        if let Some(r) = self.npcs.comes.raid {
            let mut up = 0;
            let mut fights = false;
            for n in self.npcs.list.iter() {
                if n.band == r.band && !n.dead {
                    up += 1;
                    fights = fights || n.eyes.known.iter().any(|k| k.what == survival::npcio::PERSON && k.id == PLAYER && k.since < 20.0);
                }
            }
            let left = if fights { r.left } else { r.left - s.dt };
            if up == 0 {
                self.npcs.comes.raid = None;
                return;
            }
            self.npcs.comes.raid = Some(Raid { band: r.band, left: left });
            if left <= 0.0 && left > -s.dt * 1.5 {
                // home: away from the player, and out of the world when nobody sees them go
                for n in self.npcs.list.iter_mut() {
                    if n.band == r.band {
                        let p = n.place();
                        let (ux, uy) = (p[0] - self.player.x, p[1] - self.player.y);
                        let d = (ux * ux + uy * uy).sqrt().max(1.0);
                        n.eyes.sent = Some(Spot { what: LAST_SEEN, id: r.band, at: [p[0] + ux / d * 2000.0, p[1] + uy / d * 2000.0, p[2]], worth: 1.0, side: 0 });
                    }
                }
            }
            if left < -5.0 {
                let mut k = 0;
                while k < self.npcs.list.len() {
                    let goes = self.npcs.list[k].band == r.band && !self.npcs.list[k].dead;
                    let (d, unseen) = if goes { self.may_go(world, &s.aim, k) } else { (0.0, false) };
                    if unseen && d > RAID_GONE {
                        self.npcs.list.remove(k);
                    } else {
                        k += 1;
                    }
                }
                if left < -240.0 {
                    self.npcs.comes.raid = None; // (whoever is left stays, as a stranger)
                }
            }
            return;
        }
        if (!self.mode.raids || self.foes.nobody) && self.npcs.comes.raid_in > 0.0 {
            return;
        }
        self.npcs.comes.raid_in -= s.dt;
        if self.npcs.comes.raid_in > 0.0 {
            return;
        }
        for _ in 0..TRIES {
            let turn = self.npcs.comes.rng.next_f32() * TWO_PI;
            let far = RAID_FROM + RAID_FARTHER * self.npcs.comes.rng.next_f32() as f64;
            let (x, y) = (self.player.x + cos(turn) as f64 * far, self.player.y + sin(turn) as f64 * far);
            if !self.arrival_ok(world, &s.aim, x, y, 14.0) {
                continue;
            }
            let count = npc::raiders(self.night.lived, self.npcs.comes.rng.next_f32() as f64);
            let may = self.sleepers(world, &s.aim);
            if !self.room_for(&may, count, far) {
                break;
            }
            let band = self.npc_group(world, Role::Bandit, Nature::Hostile, count, [x, y]);
            let (a, b) = (self.npcs.comes.rng.next_f32() as f64 - 0.5, self.npcs.comes.rng.next_f32() as f64 - 0.5);
            let at = [self.player.x + a * 2.0 * RAID_ERROR, self.player.y + b * 2.0 * RAID_ERROR, self.player.z];
            for n in self.npcs.list.iter_mut() {
                if n.band == band {
                    n.eyes.sent = Some(Spot { what: LAST_SEEN, id: band, at: at, worth: 1.0, side: 0 });
                }
            }
            self.npcs.comes.raid = Some(Raid { band: band, left: RAID_LOOKS });
            self.npcs.comes.raids += 1;
            self.npcs.comes.raid_in = RAID_WAIT + RAID_SPREAD * self.npcs.comes.rng.next_f32() as f64;
            self.event(EventKind::NpcRaid, x, y, world.footing(x, y), count as f64);
            return;
        }
        self.npcs.comes.raid_in = 0.4; // no good place or no room: again in a moment
    }

    // `npc ...` of the console.
    pub(crate) fn npc_command(&mut self, arg: &str) -> String {
        if !self.npcs.on {
            return "no NPCs in this game (FANG_NPCS=1)".to_string();
        }
        let words: Vec<&str> = arg.split_whitespace().collect();
        if words.len() == 0 {
            return SHAPES.to_string();
        }
        match words[0] {
            "clear" => {
                self.npcs.list.clear();
                self.npcs.comes.raid = None;
                return "all gone".to_string();
            }
            "list" => return self.npc_list(),
            "watch" => {
                self.npcs.watch = !self.npcs.watch;
                return if self.npcs.watch { "what they know stands over their heads".to_string() } else { "no longer".to_string() };
            }
            "raid" => {
                self.npcs.comes.raid = None;
                self.npcs.comes.raid_in = 0.0;
                return "a band is on its way".to_string();
            }
            "tune" => {
                let wrong = self.npcs.skills.tune(&words[1..].join(" "));
                if wrong.len() > 0 || words.len() < 2 {
                    return format!("npc tune LEVEL|all NAME VALUE; the names: {}", survival::npc::NAMES.join(" "));
                }
                return "from the next one on".to_string();
            }
            _ => {}
        }
        let role = match Role::find(words[0]) {
            Some(r) => r,
            None => return SHAPES.to_string(),
        };
        let mut nature = role.usual();
        let mut mix: Option<Mix> = None; // the levels asked for, else those that would come by themselves
        let mut count = 1;
        for w in words[1..].iter() {
            if let Some(m) = Mix::parse(w) {
                mix = Some(m);
            } else if let Some(n) = Nature::find(w) {
                nature = n;
            } else if let Ok(n) = w.parse::<usize>() {
                count = n.max(1).min(16);
            } else {
                return SHAPES.to_string();
            }
        }
        let band = if count > 1 { self.npcs.next_band } else { 0 };
        if band != 0 {
            self.npcs.next_band += 1;
        }
        for k in 0..count {
            let roll = self.npcs.comes.rng.next_f32() as f64;
            let level = match &mix {
                Some(m) => m.draw(roll),
                None => npc::of_group(self.night.lived, k, count, roll),
            };
            self.npcs.comes.asked.push(Newcomer { role: role, nature: nature, level: level, band: band, number: k as u8, at: [0.0; 3], indoors: false, yaw: 0.0, kit: true });
        }
        format!("{} {} {}", count, nature.name(), role.name())
    }

    fn npc_list(&self) -> String {
        let mut all: Vec<String> = Vec::new();
        for n in self.npcs.list.iter() {
            all.push(self.npc_told(n));
        }
        if all.len() == 0 { "nobody".to_string() } else { all.join("; ") }
    }

    // One of them in a few words, with its place as `tp X Y` takes it.
    pub fn npc_told(&self, n: &Npc) -> String {
        let p = n.place();
        let far = ((p[0] - self.player.x) * (p[0] - self.player.x) + (p[1] - self.player.y) * (p[1] - self.player.y)).sqrt() * 0.03;
        let state = if n.dead { "dead".to_string() } else { format!("hp {}", n.needs.health.ceil() as i64) };
        let does = if n.dead { "" } else { n.mood() };
        format!("{} ({} {} {}) {} m, at {} {}, {}, {}, {}", GIVEN[n.name as usize], n.nature.name(), n.level.name(), n.role.name(), far.round() as i64, p[0] as i64, p[1] as i64, state, survival::weapon::def(n.hands.weapon).name, does)
    }
}
