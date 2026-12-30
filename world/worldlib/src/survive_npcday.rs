// survive_npcday - an NPC's day when nobody is after it: what there is to take, search, look through and board up near by, the work itself, eating and dressing
// wounds, and what it leaves when it dies (docs/design/npcs.md). Owner: the NPC slice.
//
// npc_errands offers places (Spot), each with what it stands for (Offer); a place keeps its point for as long as it is offered. npc_work does what the driver
// holds `act` for there, after a while, and looks again at the world before it does it. A builder that has no more wood breaks up furniture, by the player's
// rule (survival::breaking). Nothing here goes through the player's bag, hands or screen, and nothing draws dice.

use survival::bag::{self, Bag, Stack};
use survival::breaking::{self, JOINERY};
use survival::foe::FoeKind;
use survival::item::{self, ItemId, Kind};
use survival::loot;
use survival::needs;
use survival::npc::Role;
use survival::npcio::{Controls, Hand, BODY, HOUSE, OPENING, POST, THING};
use survival::structure::{self, Stage, BAR, MAX_PARTS, PLANKS};
use survival::weapon;
use worldgen::civic;
use worldgen::furnish::Piece;

use fang::math::{cos, sin, TWO_PI};

use crate::breakwall::same;
use crate::doors::SWING_TIME;
use crate::housewalk::{find_plan, to_world, Cut, HouseWalk};
use crate::obstacle::Obstacle;
use crate::shelves::{arm_reaches, house_key, Thing};
use crate::survive::{EventKind, Survival, BY_ANOTHER, CHEST};
use crate::survive_fortify::{Fort, EVENT, WIDE};
use crate::survive_loot::{mix, NPC_BODY};
use crate::survive_npceyes::in_order;
use crate::survive_npchands::takes;
use crate::survive_npcs::{Npc, Spot, STEP};
use crate::world::World;
use crate::wreck::{made_of, PieceHit};

const KNOWS: f64 = 700.0; // units: things and bodies farther off it does not know of,
const LIT: f64 = 9000.0; // in a round guns with a light over them (royaledraw.rs), and
const UPGRADE_LIT: f64 = 3000.0; // nearby upgrades for bots that only have a weak gun or low ammo
const HOUSES: f64 = 1500.0; // houses farther off than this,
const FROM_HOME: f64 = 2400.0; // and a builder goes no farther from home, unless it is hungry or thirsty and has nothing left (houses do not fill up again)
const ON_THE_WAY: f64 = 1.5; // what it is on its way to it still knows of so many times as far off: the way out of a door may lead away from it at first
const WATCHES: f64 = 45.0; // seconds a builder watches from one place in its house before it goes to another,
const WATCH_FROM: u32 = 5; // of so many
const HACKS: f64 = 46.0; // units: so near its chest a piece of furniture has to be to be broken up
const WRECKS: usize = 1500; // of the 4000 broken pieces a world keeps: from there on it breaks none
const TAKES: f64 = 0.5; // seconds to take a thing,
const SEARCHES: f64 = 2.5; // and to search a body
const LOOKS_ROUND: f64 = 25.0; // seconds in a house after which it has looked through it,
const LOOKED_IN: f64 = 6.0; // and if it leaves before: after so many it does not come back either
const HERE: f64 = 0.45; // what lies in the house it is in is worth this at least: as much as the next house
const LOOKED: usize = 24; // so many houses it remembers to have looked through,
const KEPT: usize = 32; // and so many bodies searched and places given up
const OFFERS: usize = 6;
const RAYS: usize = 8; // lines of sight for things and bodies not yet offered, in one asking
const ARM: f64 = 30.0; // it reaches so much farther than the player: it has "got there" some way off the place
const ROOM: f64 = 11.0; // it needs round it to stand (a walker on a way through a house is taken to be so wide)
const MAGAZINES: u32 = 4; // of rounds for a gun: it looks for more while it has fewer
const BANDAGES: u32 = 3; // the same
const MEALS: u32 = 3; // and for food, and for drink
const HUNGRY: f64 = 70.0; // a builder with nothing to eat or drink goes out below this
const GATHERS: u32 = 6; // boards (one of wood, two nails) a builder has the material for before it comes home, once it is out
const WOOD: u32 = 24; // what a builder carries at most
const NAILS: u32 = 48;

// What an offered place stands for.
#[derive(Clone, Copy)]
enum Of {
    Ground(u32),          // Ground::id
    Shelf(i64, i64, u64), // the house's lot and the thing's id
    Dead(u32, FoeKind),   // BodyRef
    House(i64, i64),
    Gap(Gap),
    Wood(Wood),
    Post,
}

// An opening of the home.
#[derive(Clone, Copy)]
struct Gap {
    lot: (i64, i64),
    cut: Cut,
    kind: u8, // structure::PLANKS a window, BAR a door
}

// A piece of furniture to break up.
#[derive(Clone, Copy)]
struct Wood {
    lot: (i64, i64),
    piece: Piece,
    mid: [f64; 3], // its middle, no higher than the chest
}

#[derive(Clone, Copy)]
struct Offer {
    spot: Spot,
    of: Of,
}

#[derive(Clone, Copy)]
enum Task {
    Idle,
    Take(Offer),
    Search(Offer),
    Board(Offer, u32), // and the piece it has put up there, 0: none yet
    Hack(Offer),       // one blow at it, and then the next
    Use(ItemId),
}

// The house a builder has made its own.
#[derive(Clone, Copy)]
struct Home {
    lot: (i64, i64),
    at: [f64; 3],      // a place inside
    door: Option<Cut>, // the one it leaves itself
}

pub struct Day {
    pub work: f64,        // seconds what it is doing still takes: it stands still meanwhile
    pub worked: f64,      // when it last was at something (Npc::age)
    astray: bool,         // it has a house, but nothing left to eat or drink, nor anywhere near
    pub before: Option<[f64; 2]>, // where that is: it faces it
    pub left: Vec<Stack>, // dead: what lies on its body and the player has not searched
    task: Task,
    spent: f64, // seconds on the stage of a piece
    offers: Vec<Offer>,
    searched: Vec<u32>,
    given_up: Vec<(u8, u32)>, // places that came to nothing: what, id
    looked: Vec<(i64, i64)>,
    inside: Option<((i64, i64), f64)>, // the house it is looking round, and since when (Npc::age)
    home: Option<Home>,
}

impl Day {
    pub fn new() -> Day {
        Day { work: 0.0, worked: -9.0, astray: false, before: None, left: Vec::new(), task: Task::Idle, spent: 0.0, offers: Vec::new(), searched: Vec::new(), given_up: Vec::new(), looked: Vec::new(), inside: None, home: None }
    }

    pub fn busy(&self) -> bool {
        self.work > 0.0
    }

    // How many houses it has looked through, and where its own is.
    pub fn has_looked(&self) -> usize {
        self.looked.len()
    }

    pub fn home_at(&self) -> Option<[f64; 3]> {
        self.home.map(|h| h.at)
    }

    // Has it a tool in its hands?
    pub(crate) fn wields(&self) -> bool {
        if let Task::Hack(_) = self.task { true } else { false }
    }

    // Has it a house of its own, a way there, and no need to look for its bread elsewhere?
    pub(crate) fn settled(&self) -> bool {
        self.home.map_or(false, |h| !self.gave_up(POST, post_of(h.lot))) && !self.astray
    }

    fn has_seen(&mut self, lot: (i64, i64)) {
        if !self.looked.contains(&lot) {
            if self.looked.len() >= LOOKED {
                self.looked.remove(0);
            }
            self.looked.push(lot);
        }
    }

    fn gave_up(&self, what: u8, id: u32) -> bool {
        self.given_up.contains(&(what, id))
    }

    fn give_up(&mut self, what: u8, id: u32) {
        if !self.gave_up(what, id) {
            if self.given_up.len() >= KEPT {
                self.given_up.remove(0);
            }
            self.given_up.push((what, id));
        }
    }

    fn offered(&self, what: u8, id: u32) -> Option<Offer> {
        self.offers.iter().find(|o| o.spot.what == what && o.spot.id == id).copied()
    }

    pub(crate) fn stop(&mut self) {
        self.task = Task::Idle;
        self.work = 0.0;
        self.before = None;
    }
}

// ---- what a thing is worth to it ------------------------------------------------------------------------------------------------------------

fn gun_of(what: ItemId) -> Option<u8> {
    let d = item::def(what);
    if d.kind == Kind::Weapon && weapon::def(d.weapon).gun { Some(d.weapon) } else { None }
}

fn blade_of(what: ItemId) -> Option<u8> {
    let d = item::def(what);
    if d.kind == Kind::Weapon && !weapon::def(d.weapon).gun { Some(d.weapon) } else { None }
}

// Damage a second of what is swung, and how far it does it.
fn bite(w: u8) -> f64 {
    let d = weapon::def(w);
    d.damage / d.cooldown.max(0.05) * d.reach
}

// Damage a second, and what a full magazine adds to that.
fn power(w: u8) -> f64 {
    let d = weapon::def(w);
    d.damage * (d.pellets.max(1) as f64) / d.cooldown.max(0.05) * (0.5 + (d.magazine.min(30) as f64) / 60.0)
}

fn backpack(what: ItemId) -> bool {
    bag::is_clothing(what) && bag::slot(what) == bag::slot(item::DAYPACK)
}

fn cells(what: ItemId) -> u32 {
    let (across, down) = bag::grid(what);
    across as u32 * down as u32
}

// How many bandages and the like it carries.
pub(crate) fn dressings(b: &Bag) -> u32 {
    b.list.iter().filter(|e| item::def(e.item).kind == Kind::Heal).map(|e| e.count as u32).sum()
}

// Something to eat or to drink, and rather that one than this one?
fn meal(what: ItemId) -> Option<bool> {
    let d = item::def(what);
    if (d.kind == Kind::Food || d.kind == Kind::Drink) && (d.food > 0.0 || d.water > 0.0) { Some(d.water > d.food) } else { None }
}

// How many meals it carries, or how many drinks.
fn stocked(b: &Bag, wet: bool) -> u32 {
    b.list.iter().filter(|e| meal(e.item) == Some(wet)).map(|e| e.count as u32).sum()
}

// How much good it would do it to eat or drink this now; 0 and less: none. (Dry food makes thirsty.)
fn feeds(n: &Npc, what: ItemId) -> f64 {
    let d = item::def(what);
    let (food, water) = (needs::MAX - n.needs.food, needs::MAX - n.needs.water);
    if meal(what).is_some() { d.food.min(food) * food + d.water.min(water) * water } else { 0.0 }
}

// How many of the things it carries would do it good to eat or drink now.
pub(crate) fn meals(n: &Npc) -> u32 {
    n.bag.list.iter().filter(|e| feeds(n, e.item) > 0.0).map(|e| e.count as u32).sum()
}

// Its bag with the pack `what` in place of the smaller one it wears, all that was in that one with it; and the old one. None: no bigger, or not all goes in.
fn repacked(b: &Bag, what: ItemId) -> Option<(Bag, ItemId)> {
    let place = bag::slot(what);
    let worn = b.list.iter().find(|e| e.place == place).copied()?;
    if cells(what) <= cells(worn.item) {
        return None;
    }
    let mut with = b.copy();
    let parted = with.lift(bag::Cell::of(&worn));
    if parted.len() == 0 || !with.receive(&[bag::loose(what, 1)]) {
        return None;
    }
    for k in 1..parted.len() {
        let e = parted[k];
        let went = if bag::is_clothing(e.item) { with.receive(&[bag::loose(e.item, 1)]) } else { with.add(e.item, e.count) == e.count };
        if !went {
            return None;
        }
    }
    Some((with, worn.item))
}

// 0..1: how much good one of these would do it, if it can carry it; 0: it is left.
fn useful(n: &Npc, what: ItemId) -> f64 {
    let d = item::def(what);
    if backpack(what) {
        let worn = n.bag.list.iter().any(|e| e.place == bag::slot(what));
        let goes = if worn { repacked(&n.bag, what).is_some() } else { n.bag.takes(what) };
        return if goes { 0.5 } else { 0.0 };
    }
    let worth = if let Some(w) = gun_of(what) {
        let mut best: f64 = 0.0;
        for e in n.bag.list.iter() {
            if let Some(o) = gun_of(e.item) {
                let rounds = n.bag.count(weapon::def(o).ammo) + n.hands.loaded[o as usize] as u32;
                best = best.max(power(o) * if rounds > 0 { 1.0 } else { 0.3 });
            }
        }
        if best <= 0.0 || power(w) > best * 1.15 { 1.0 } else { 0.0 }
    } else if let Some(w) = blade_of(what) {
        // something to strike with: badly wanted by one who has no gun
        let mut best: f64 = 0.0;
        for e in n.bag.list.iter() {
            best = best.max(blade_of(e.item).map_or(0.0, bite));
        }
        let gun = n.bag.list.iter().any(|e| gun_of(e.item).is_some());
        if best <= 0.0 { if gun { 0.35 } else { 0.9 } } else if !gun && bite(w) > best * 1.25 { 0.5 } else { 0.0 }
    } else if n.bag.list.iter().any(|e| gun_of(e.item).map_or(false, |g| weapon::def(g).ammo == what)) {
        // (the rest is left for others, the player for one)
        let most = n.bag.list.iter().filter_map(|e| gun_of(e.item)).filter(|g| weapon::def(*g).ammo == what).map(|g| weapon::def(g).magazine as u32 * MAGAZINES).max().unwrap_or(0);
        if n.bag.count(what) < most.max(20) { 0.8 } else { 0.0 }
    } else if d.kind == Kind::Heal {
        if dressings(&n.bag) < BANDAGES { 0.7 } else { 0.0 }
    } else if let Some(wet) = meal(what) {
        // (of each so many: with a pack full of crackers it still takes the water)
        let has = stocked(&n.bag, wet);
        if has >= MEALS {
            0.0
        } else {
            // (in steps: what is offered does not change with every bite of hunger)
            let empty = ((needs::MAX - if wet { n.needs.water } else { n.needs.food }) / needs::MAX * 4.0).floor() / 4.0;
            (0.3 + 0.6 * empty) * (1.0 - has as f64 / MEALS as f64)
        }
    } else if n.role == Role::Builder && (what == item::WOOD && n.bag.count(what) < WOOD || what == item::NAILS && n.bag.count(what) < NAILS) {
        0.6
    } else {
        0.0
    };
    if worth > 0.0 && n.bag.takes(what) { worth } else { 0.0 }
}

// The number of a thing on the shelves of a house among the places offered.
fn shelf_id(lot: (i64, i64), id: u64) -> u32 {
    0x8000_0000 | mix(mix(lot.0 as u32, lot.1 as u32), mix(id as u32, (id >> 32) as u32))
}

// Has somebody put up boards there? It is somebody's house then, the player's perhaps.
fn claimed(world: &World, h: &HouseWalk) -> bool {
    world.doors.forts.iter().any(|f| f.lot_x == h.spec.lcx && f.lot_y == h.spec.lcy)
}

// The number of the place inside its home where a builder watches.
fn post_of(lot: (i64, i64)) -> u32 {
    mix(mix(lot.0 as u32, lot.1 as u32), 7)
}

fn affords(b: &Bag, s: &Stage) -> bool {
    for k in 0..MAX_PARTS {
        if b.count(s.parts[k].item) < s.parts[k].count as u32 {
            return false;
        }
    }
    true
}

fn flat(a: [f64; 3], x: f64, y: f64) -> f64 {
    ((a[0] - x) * (a[0] - x) + (a[1] - y) * (a[1] - y)).sqrt()
}

// ---- houses ------------------------------------------------------------------------------------------------------------------------------------

fn walk_of(world: &World, lot: (i64, i64)) -> Option<&HouseWalk> {
    for &i in world.open_slots.iter() {
        for h in world.slots[i].open.iter() {
            if house_key(&h.spec) == lot {
                return Some(h);
            }
        }
    }
    None
}

// The open house one is in.
fn house_round(world: &World, at: [f64; 3]) -> Option<&HouseWalk> {
    for &i in world.open_slots.iter() {
        for h in world.slots[i].open.iter() {
            if h.indoors(at[0], at[1], at[2] + 30.0) {
                return Some(h);
            }
        }
    }
    None
}

// Is there room to stand at (x, y), feet at z, in this house? (Brushing something is no matter: a narrow passage is still a place.)
fn free(world: &World, h: &HouseWalk, x: f64, y: f64, z: f64) -> bool {
    let (mut px, mut py) = (x, y);
    let _ = world.push_houses(&mut px, &mut py, ROOM, z);
    h.indoors(x, y, z + 5.0) && (px - x) * (px - x) + (py - y) * (py - y) < 1.0
}

// A place to stand on the ground floor: near the middle of the house, or, with `turn`, another.
fn stand_in(world: &World, h: &HouseWalk, turn: usize) -> Option<[f64; 3]> {
    const PARTS: [f64; 7] = [0.5, 0.35, 0.65, 0.22, 0.78, 0.1, 0.9];
    let z = h.floor_z(0);
    let all = PARTS.len() * PARTS.len();
    for k in 0..all {
        let k = (k + turn * 11) % all;
        let (x, y) = to_world(&h.spec, h.a0 + (h.a1 - h.a0) * PARTS[k / PARTS.len()], h.f0 + (h.f1 - h.f0) * PARTS[k % PARTS.len()]);
        if free(world, h, x, y, z) {
            return Some([x, y, z]);
        }
    }
    None
}

// What a blow at a piece of furniture meets, struck from `from`: that piece, near enough and with nothing before it.
fn meets(world: &World, from: [f64; 3], w: &Wood, reach: f64, near: &mut Vec<Obstacle>) -> Option<PieceHit> {
    let a = [from[0], from[1], from[2] + CHEST];
    let m = world.furniture_met(a, w.mid)?;
    let same = m.piece.kind == w.piece.kind && m.piece.floor == w.piece.floor && (m.piece.x - w.piece.x).abs() < 0.5 && (m.piece.y - w.piece.y).abs() < 0.5;
    let open = world.sight_blocked(a, w.mid, near).map_or(true, |t| t > m.t - 0.08) && world.wall_met(a, w.mid, true).map_or(true, |c| c.t > m.t);
    if same && open && flat(from, w.mid[0], w.mid[1]) * m.t < reach { Some(m) } else { None }
}

// A place to stand from which it can be struck.
fn stands_to(world: &World, h: &HouseWalk, w: &Wood, near: &mut Vec<Obstacle>) -> Option<[f64; 3]> {
    let z = h.floor_z(w.piece.floor);
    for far in [14.0, 22.0, 32.0] {
        for turn in 0..12 {
            let a = TWO_PI * (turn as f32) / 12.0;
            let (x, y) = (w.mid[0] + cos(a) as f64 * (w.piece.hx.min(w.piece.hy) + far), w.mid[1] + sin(a) as f64 * (w.piece.hx.min(w.piece.hy) + far));
            if free(world, h, x, y, z) && meets(world, [x, y, z], w, HACKS, near).is_some() {
                return Some([x, y, z]);
            }
        }
    }
    None
}

// What it breaks wood with, of all it has: the least time for it.
fn axe_of(n: &Npc) -> u8 {
    let long = |w: u8| breaking::blows(w, JOINERY) * weapon::def(w).cooldown;
    let mut best = weapon::FISTS;
    for e in n.bag.list.iter() {
        if let Some(w) = blade_of(e.item) {
            if breaking::blows(w, JOINERY) > 0.0 && long(w) < long(best) {
                best = w;
            }
        }
    }
    best
}

// A step of `d` inside from the wall of an opening in an outer wall, `off` along it.
fn before(h: &HouseWalk, c: &Cut, off: f64, d: f64) -> (f64, f64) {
    // (from side 0 and 2 the low face looks out)
    let low = !(c.side == 0 || c.side == 2);
    let v = if low { c.t0 - d } else { c.t1 + d };
    let u = (c.lo + c.hi) * 0.5 + off;
    if c.along_i { to_world(&h.spec, u, v) } else { to_world(&h.spec, v, u) }
}

fn is_shut(h: &HouseWalk, c: &Cut) -> bool {
    h.doors.iter().any(|q| !q.open && q.hp > 0.0 && same(&h.cuts[q.cut], c))
}

fn barred(world: &World, h: &HouseWalk, c: &Cut) -> bool {
    world.doors.forts.iter().any(|f| f.kind == BAR && f.lot_x == h.spec.lcx && f.lot_y == h.spec.lcy && same(&f.cut, c))
}

// The middle of an opening, on the face inside.
fn face(world: &World, g: &Gap) -> Option<[f64; 3]> {
    let h = walk_of(world, g.lot)?;
    let (x, y) = before(h, &g.cut, 0.0, 0.0);
    Some([x, y, (g.cut.z0 + g.cut.z1) * 0.5])
}

impl Survival {
    // A place to stand from which thing `t` of a house can be got at.
    fn npc_stands_by(&mut self, world: &World, h: &HouseWalk, t: &Thing) -> Option<[f64; 3]> {
        let mut k = 0;
        while k + 1 < h.storeys && t.z >= h.floor_z(k + 1) - 1.0 {
            k += 1;
        }
        let z = h.floor_z(k);
        for far in [14.0, 26.0, 38.0, 44.0] {
            for turn in 0..8 {
                let a = TWO_PI * (turn as f32) / 8.0;
                let (x, y) = (t.front.0 + cos(a) as f64 * far, t.front.1 + sin(a) as f64 * far);
                if free(world, h, x, y, z) && arm_reaches(world, t, x, y, z, -4.0, &mut self.npcs.near) {
                    return Some([x, y, z]);
                }
            }
        }
        None
    }

    // Has it now looked through the house it is in?
    fn npc_looks_round(&mut self, world: &World, n: &mut Npc) {
        let lot = match house_round(world, n.place()) {
            Some(h) => house_key(&h.spec),
            None => {
                if let Some((was, since)) = n.day.inside {
                    if n.age - since > LOOKED_IN {
                        n.day.has_seen(was);
                    }
                }
                n.day.inside = None;
                return;
            }
        };
        if n.day.looked.contains(&lot) {
            return;
        }
        let since = match n.day.inside {
            Some((l, since)) if l == lot => since,
            _ => n.age,
        };
        n.day.inside = Some((lot, since));
        // (while its things are not laid out there is nothing to judge it by)
        let done = match self.loot.shelves.houses.iter().find(|q| q.hx == lot.0 && q.hy == lot.1) {
            Some(q) => !q.things.iter().any(|t| useful(n, t.stack.item) > 0.0 && !n.day.gave_up(THING, shelf_id(lot, t.id))),
            None => false,
        };
        if done || n.age - since >= LOOKS_ROUND {
            n.day.has_seen(lot);
        }
    }

    // A builder without a house takes the nearest one that is a dwelling with a window to board.
    fn npc_settles(&mut self, world: &World, n: &mut Npc) {
        if n.role != Role::Builder || n.day.home.is_some() {
            return;
        }
        // (those who build together live together)
        let mut first: Option<(u8, Option<Home>)> = None;
        for o in self.npcs.list.iter() {
            if o.id != 0 && !o.dead && n.band != 0 && o.band == n.band && o.number < n.number && o.role == Role::Builder && first.map_or(true, |f| o.number < f.0) {
                first = Some((o.number, o.day.home));
            }
        }
        if let Some(f) = first {
            n.day.home = f.1;
            return;
        }
        let here = n.place();
        let mut near = HOUSES;
        for &i in world.open_slots.iter() {
            for h in world.slots[i].open.iter() {
                let d = flat(here, h.cx, h.cy);
                if d >= near || !civic::homes(h.spec.civic) || claimed(world, h) || !h.cuts.iter().any(|c| c.floor == 0 && c.side >= 0 && !c.door) {
                    continue;
                }
                let at = match stand_in(world, h, 0) {
                    Some(at) => at,
                    None => continue,
                };
                let outer = |c: &&Cut| c.floor == 0 && c.side >= 0 && c.door;
                let door = h.cuts.iter().filter(outer).find(|c| c.front).or_else(|| h.cuts.iter().find(outer)).copied();
                near = d;
                n.day.home = Some(Home { lot: house_key(&h.spec), at: at, door: door });
            }
        }
    }

    // The ground floor windows of its home that have nothing on them, and the shut outer doors without a beam but the one it keeps.
    fn npc_gaps(&self, world: &World, n: &Npc) -> Vec<Gap> {
        let mut out: Vec<Gap> = Vec::new();
        let home = match n.day.home {
            Some(h) => h,
            None => return out,
        };
        let h = match walk_of(world, home.lot) {
            Some(h) => h,
            None => return out,
        };
        if !world.doors.worked || !self.mode.blueprint_build {
            return out;
        }
        for c in h.cuts.iter() {
            if c.floor != 0 || c.side < 0 {
                continue;
            }
            if !c.door {
                if !h.window_gone(c) && !world.boarded(&h.spec, c) {
                    out.push(Gap { lot: home.lot, cut: *c, kind: PLANKS });
                }
            } else if !home.door.map_or(false, |k| same(&k, c)) && c.hi - c.lo <= WIDE && is_shut(h, c) && !barred(world, h, c) {
                out.push(Gap { lot: home.lot, cut: *c, kind: BAR });
            }
        }
        out
    }

    // Where a candidate is stood at or gone to, if there is such a place. `rays`: lines of sight still to be had.
    fn npc_place_of(&mut self, world: &World, n: &mut Npc, mut o: Offer, rays: &mut usize) -> Option<Offer> {
        // one that was offered keeps its place
        if let Some(had) = n.day.offered(o.spot.what, o.spot.id) {
            o.spot.at = had.spot.at;
            return Some(o);
        }
        let at = o.spot.at;
        let place = match o.of {
            Of::Ground(_) | Of::Dead(..) => {
                // what is in the house with it, or what it sees
                if !house_round(world, n.place()).map_or(false, |h| h.indoors(at[0], at[1], at[2] + 4.0)) {
                    if self.mode.round && flat(n.place(), at[0], at[1]) > KNOWS {
                        return Some(o); // (its light is seen over whatever stands between)
                    }
                    if *rays == 0 {
                        return None;
                    }
                    *rays -= 1;
                    let eye = n.eye();
                    if !self.npc_line(world, eye, [at[0], at[1], at[2] + 6.0]) {
                        return None;
                    }
                }
                Some(at)
            }
            Of::Shelf(hx, hy, id) => {
                let h = walk_of(world, (hx, hy))?;
                let t = self.loot.shelves.thing(hx, hy, id)?;
                self.npc_stands_by(world, h, &t)
            }
            Of::House(hx, hy) => stand_in(world, walk_of(world, (hx, hy))?, 0),
            Of::Wood(w) => {
                let h = walk_of(world, w.lot)?;
                stands_to(world, h, &w, &mut self.npcs.near)
            }
            Of::Gap(g) => {
                let h = walk_of(world, g.lot)?;
                let z = h.floor_z(0);
                let mut found = None;
                // (furniture may stand under a window: from farther off then, or from beside it)
                for d in [22.0, 14.0, 34.0, 46.0, 56.0] {
                    for off in [0.0, -6.0, 6.0, -12.0, 12.0, -18.0, 18.0, -24.0, 24.0, -36.0, 36.0] {
                        let (x, y) = before(h, &g.cut, off, d);
                        if found.is_none() && free(world, h, x, y, z) {
                            found = Some([x, y, z]);
                        }
                    }
                }
                found
            }
            Of::Post => Some(at),
        };
        match place {
            Some(p) => {
                o.spot.at = p;
                Some(o)
            }
            None => {
                n.day.give_up(o.spot.what, o.spot.id);
                None
            }
        }
    }

    // The best of `may` that there is a place for, up to OFFERS of them all.
    fn npc_best(&mut self, world: &World, n: &mut Npc, may: &Vec<Offer>, taken: &mut Vec<Offer>) {
        let here = n.place();
        let mut rays = RAYS;
        for k in in_order(may.iter().map(|o| o.spot.worth / (1.0 + flat(here, o.spot.at[0], o.spot.at[1]) / 600.0)).collect()) {
            if taken.len() >= OFFERS {
                break;
            }
            let o = may[k];
            if n.day.gave_up(o.spot.what, o.spot.id) || taken.iter().any(|t| t.spot.what == o.spot.what && t.spot.id == o.spot.id) {
                continue;
            }
            if let Some(o) = self.npc_place_of(world, n, o, &mut rays) {
                taken.push(o);
            }
        }
    }

    // Adds what it could do near by (npcio's THING, BODY, HOUSE, OPENING, POST) to `out`. Asked about once in a second.
    pub(crate) fn npc_errands(&mut self, world: &World, n: &mut Npc, out: &mut Vec<Spot>) {
        // where there is no way to, it does not try again
        if n.going.lost {
            if let Some(g) = n.going.goal {
                if n.day.offered(g.what, g.id).is_some() {
                    n.day.give_up(g.what, g.id);
                }
            }
        }
        self.npc_looks_round(world, n);
        self.npc_settles(world, n);
        let here = n.place();
        let gaps = self.npc_gaps(world, n);
        let home = n.day.home;
        let inside = house_round(world, here).map(|h| house_key(&h.spec));
        let at_home = home.map_or(false, |h| inside == Some(h.lot));
        // a builder goes out when it is short of something, else it stays in; and out there it gets enough for several boards
        let gathers = gaps.len() > 0 && !at_home && n.bag.count(item::WOOD).min(n.bag.count(item::NAILS) / 2) < GATHERS;
        let short = gathers || gaps.iter().any(|g| !affords(&n.bag, &structure::stage(g.kind, 0)));
        let hungry = n.needs.food < HUNGRY && stocked(&n.bag, false) == 0 || n.needs.water < HUNGRY && stocked(&n.bag, true) == 0;
        let roams = home.is_none() || short || hungry;
        let range = if hungry { 1.0e9 } else { FROM_HOME };
        let far = |x: f64, y: f64| home.map_or(false, |h| flat(h.at, x, y) > range);
        let goal = n.going.goal.map_or((0, 0), |g| (g.what, g.id));
        let knows = |what: u8, id: u32, d: f64, most: f64| d <= most * if goal == (what, id) { ON_THE_WAY } else { 1.0 };
        let offer = |what: u8, id: u32, at: [f64; 3], worth: f64, of: Of| Offer { spot: Spot { what: what, id: id, at: at, worth: worth, side: 0 }, of: of };
        let mut may: Vec<Offer> = Vec::new();
        // (in a round of battle royale a light stands over every gun, which who has none goes by; with a weak gun or low ammo it also spots nearby upgrades)
        let lights = self.mode.round && !n.bag.list.iter().any(|e| gun_of(e.item).is_some());
        let wants_upgrade = self.mode.round && !lights && n.bag.list.iter().filter_map(|e| gun_of(e.item)).all(|w| {
            let d = weapon::def(w);
            w == weapon::PISTOL || w == weapon::SAWN_OFF || w == weapon::REVOLVER || n.bag.count(d.ammo) < d.magazine as u32
        });
        // ---- things on the ground, and in the house it is in
        for g in self.loot.ground.iter() {
            let d = flat(here, g.x, g.y);
            let is_gun = gun_of(g.stack.item).is_some();
            let lit = lights && is_gun;
            let most = if lit { LIT } else if wants_upgrade && is_gun { UPGRADE_LIT } else { KNOWS };
            if !knows(THING, g.id, d, most) || far(g.x, g.y) {
                continue;
            }
            // (who stays in takes only what is in with it; and a garment with things in it is left: they would be lost)
            let kept = !roams && !(at_home && house_round(world, [g.x, g.y, g.z]).map_or(false, |h| Some(house_key(&h.spec)) == inside));
            if kept || (bag::is_clothing(g.stack.item) && g.cargo.len() > 0) {
                continue;
            }
            let mut worth = useful(n, g.stack.item);
            if lit {
                worth += (d - KNOWS).max(0.0) / 6000.0; // (far as it is, there is nothing better to do)
            }
            if worth > 0.0 {
                may.push(offer(THING, g.id, [g.x, g.y, g.z], worth, Of::Ground(g.id)));
            }
        }
        if let Some((hx, hy)) = inside {
            if roams || at_home {
                for q in self.loot.shelves.houses.iter() {
                    if q.hx != hx || q.hy != hy {
                        continue;
                    }
                    for t in q.things.iter() {
                        let worth = useful(n, t.stack.item);
                        if worth > 0.0 {
                            may.push(offer(THING, shelf_id((hx, hy), t.id), [t.x, t.y, t.z], worth.max(HERE), Of::Shelf(hx, hy, t.id)));
                        }
                    }
                }
            }
        }
        if roams {
            // ---- the dead
            self.fill_bodies();
            let mut k = 0;
            while let Some(b) = self.body_at(k) {
                k += 1;
                if !knows(BODY, b.id, flat(here, b.x, b.y), KNOWS) || far(b.x, b.y) {
                    continue;
                }
                if n.day.searched.contains(&b.id) || self.body_in_hand(b.id) || self.body_holds(b.id, b.kind).len() == 0 {
                    continue;
                }
                may.push(offer(BODY, b.id, [b.x, b.y, b.z], 0.5, Of::Dead(b.id, b.kind)));
            }
            // ---- houses
            for &i in world.open_slots.iter() {
                for h in world.slots[i].open.iter() {
                    let d = flat(here, h.cx, h.cy);
                    let (hx, hy) = house_key(&h.spec);
                    // (a builder knows the houses round its own, wherever it is in it)
                    if !knows(HOUSE, mix(hx as u32, hy as u32), d, if home.is_some() { FROM_HOME } else { HOUSES }) || far(h.cx, h.cy) {
                        continue;
                    }
                    // (only one whose things are laid out: else there would be nothing to see in it)
                    if n.day.looked.contains(&(hx, hy)) || !self.loot.shelves.houses.iter().any(|q| q.hx == hx && q.hy == hy) {
                        continue;
                    }
                    // (the one it is in: only until it knows what there is, and that comes first)
                    let worth = if inside == Some((hx, hy)) { 0.1 } else { 0.45 - 0.05 * (d / 375.0).floor() };
                    may.push(offer(HOUSE, mix(hx as u32, hy as u32), [h.cx, h.cy, h.floor_z(0)], worth, Of::House(hx, hy)));
                }
            }
        }
        // ---- furniture to break up, where it is short of boards: in houses that are nobody's first, in its own when there is none left to look through
        if short && world.doors.wrecks.len() < WRECKS && !(at_home && may.iter().any(|o| o.spot.what == HOUSE && !n.day.gave_up(HOUSE, o.spot.id))) {
            if let Some(h) = house_round(world, here).filter(|h| at_home || !claimed(world, h)) {
                let lot = house_key(&h.spec);
                if let Some(p) = find_plan(&world.plans, &h.spec).filter(|p| world.plans[*p].ready()) {
                    for q in world.plans[p].pieces.iter() {
                        if made_of(q.kind).map_or(true, |m| m.1 != JOINERY || m.2 < 1.0) {
                            continue;
                        }
                        let (x, y) = to_world(&h.spec, h.a0 + q.x, h.f0 + q.y);
                        let mid = [x, y, h.floor_z(q.floor) + q.base + (q.height * 0.6).min(CHEST - 4.0)];
                        let part = |v: f64| (v * 10.0).round() as i64 as u32;
                        let id = mix(mix(lot.0 as u32, lot.1 as u32), mix(mix(part(q.x), part(q.y)), q.floor as u32 * 64 + q.kind as u32)) >> 2 | 0x4000_0000;
                        may.push(offer(THING, id, [x, y, h.floor_z(q.floor)], 0.55, Of::Wood(Wood { lot: lot, piece: *q, mid: mid })));
                    }
                }
            }
        }
        // ---- openings
        let mut open: Vec<Offer> = Vec::new();
        for g in gaps.iter() {
            if !affords(&n.bag, &structure::stage(g.kind, 0)) {
                continue;
            }
            if let Some(h) = walk_of(world, g.lot) {
                let (x, y) = before(h, &g.cut, 0.0, 22.0);
                let part = |v: f64| (v * 10.0).round() as i64 as u32;
                let id = mix(mix(mix(g.lot.0 as u32, g.lot.1 as u32), mix(part(g.cut.lo), part(g.cut.t0))), g.cut.side as u32 * 8 + g.kind as u32);
                open.push(offer(OPENING, id, [x, y, h.floor_z(0)], 0.6, Of::Gap(*g)));
            }
        }
        // ---- what another of its band goes for, or is at, is that one's
        let ours: Vec<(u8, u32)> = self.npcs.list.iter().filter(|o| o.id != 0 && !o.dead && n.band != 0 && o.band == n.band && (o.number < n.number || o.day.busy())).filter_map(|o| o.going.goal).map(|g| (g.what, g.id)).collect();
        let free = |o: &Offer| o.spot.what == HOUSE || !ours.contains(&(o.spot.what, o.spot.id));
        may.retain(|o| free(o));
        open.retain(|o| free(o));
        // (nobody goes into a house that burns)
        may.retain(|o| !self.blaze.burns_at(o.spot.at[0], o.spot.at[1]));
        open.retain(|o| !self.blaze.burns_at(o.spot.at[0], o.spot.at[1]));
        // ---- the best of them, what it is at first of all
        let mut taken: Vec<Offer> = Vec::new();
        match n.day.task {
            Task::Take(o) | Task::Search(o) | Task::Board(o, _) | Task::Hack(o) => taken.push(o),
            _ => {}
        }
        let finds = |taken: &Vec<Offer>| taken.iter().any(|o| o.spot.what == THING || o.spot.what == BODY || o.spot.what == HOUSE);
        if !gathers {
            may.extend_from_slice(&open);
        }
        self.npc_best(world, n, &may, &mut taken);
        // (home with what it has when there is no more to be had out there)
        if gathers && !finds(&taken) {
            self.npc_best(world, n, &open, &mut taken);
        }
        // at home, with nothing left to board, or nothing to do it with and nothing to be had outside: it watches from inside
        let goes = roams && finds(&taken);
        // (and in need, with nothing left round here, it goes where anybody without a house would go, until it has found something)
        n.day.astray = hungry && !goes;
        if let Some(h) = home.filter(|_| !(hungry && !goes)) {
            if !goes && !taken.iter().any(|o| o.spot.what == OPENING) {
                // (from here and from there, and two of a house not from the same place)
                let turn = ((n.age / WATCHES) as u32 + n.number as u32) % WATCH_FROM;
                let id = post_of(h.lot);
                let other = if turn > 0 && at_home && !n.day.gave_up(POST, mix(id, turn)) { walk_of(world, h.lot).and_then(|w| stand_in(world, w, turn as usize)) } else { None };
                taken.push(match other {
                    Some(at) => offer(POST, mix(id, turn), at, 0.3, Of::Post),
                    None => offer(POST, id, h.at, 0.3, Of::Post),
                });
            }
        }
        taken.retain(|o| !self.blaze.burns_at(o.spot.at[0], o.spot.at[1]));
        for o in taken.iter() {
            out.push(o.spot);
        }
        n.day.offers = taken;
    }

    // ---- the work -------------------------------------------------------------------------------------------------------------------------

    fn npc_rummages(&mut self, n: &Npc) {
        let p = n.place();
        let quiet = if n.crouch > 0.5 { loot::SNEAK_NOISE } else { 1.0 };
        self.foes.noise(p[0], p[1], p[2], loot::NOISE_RADIUS * quiet);
    }

    // So many of a thing go into its bag; how many went. `fresh`: a gun that is found has some rounds in it, as for the player.
    fn npc_takes(&mut self, n: &mut Npc, s: Stack, fresh: bool) -> u16 {
        let worn = backpack(s.item) && n.bag.list.iter().any(|e| e.place == bag::slot(s.item));
        let got = if worn {
            match repacked(&n.bag, s.item) {
                Some((with, old)) => {
                    n.bag = with;
                    let p = n.place();
                    let _ = self.loot.lay(p[0], p[1], p[2], Stack { item: old, count: 1 }, Vec::new());
                    1
                }
                None => 0,
            }
        } else {
            n.bag.add(s.item, s.count)
        };
        if let Some(w) = gun_of(s.item) {
            if got > 0 && fresh {
                let some = (weapon::def(w).magazine + 1) / 2;
                n.hands.loaded[w as usize] = n.hands.loaded[w as usize].max(some);
            }
        }
        got
    }

    // The thing in its bag that would do it most good now, and the seconds it takes.
    fn npc_picks(&self, n: &Npc, hand: Hand) -> Option<(ItemId, f64)> {
        let hurt = needs::MAX - n.needs.health;
        let mut best: Option<(ItemId, f64)> = None;
        let mut most = 0.0;
        for e in n.bag.list.iter() {
            let d = item::def(e.item);
            let (good, seconds) = if hand == Hand::Bandage && d.kind == Kind::Heal {
                let stops = if d.stops_bleeding && n.needs.bleeding > 0 { 100.0 } else { 0.0 };
                let heals = d.heal.min(hurt);
                // (of two that do as much, the lesser one)
                (if heals + stops > 0.0 { heals + stops + 1.0 / (1.0 + d.heal) } else { 0.0 }, if d.heal > 40.0 { 2.5 } else { 2.0 })
            } else if hand == Hand::Meal {
                (feeds(n, e.item), if d.kind == Kind::Drink { 1.5 } else { 2.0 })
            } else {
                continue;
            };
            if good > most {
                most = good;
                best = Some((e.item, seconds));
            }
        }
        best
    }

    fn npc_brings(&mut self, at: [f64; 3], s: &Stage) {
        for k in 0..MAX_PARTS {
            if s.parts[k].count > 0 {
                self.event(EventKind::CraftPart, at[0], at[1], at[2], s.parts[k].item as f64);
            }
        }
    }

    // It is at the place, and begins.
    fn npc_begins(&mut self, world: &World, n: &mut Npc, o: Offer) {
        let here = n.place();
        match o.of {
            Of::Ground(id) => {
                if self.loot.ground.iter().any(|g| g.id == id && flat(here, g.x, g.y) <= loot::GROUND_REACH && (g.z - here[2]).abs() < 45.0) {
                    n.day.task = Task::Take(o);
                    n.day.work = TAKES;
                    n.day.before = Some([o.spot.at[0], o.spot.at[1]]);
                } else {
                    n.day.give_up(o.spot.what, o.spot.id);
                }
            }
            Of::Shelf(hx, hy, id) => {
                let t = match self.loot.shelves.thing(hx, hy, id) {
                    Some(t) => t,
                    None => return,
                };
                if !arm_reaches(world, &t, here[0], here[1], here[2], ARM, &mut self.npcs.near) {
                    n.day.give_up(o.spot.what, o.spot.id);
                    return;
                }
                n.day.task = Task::Take(o);
                n.day.work = TAKES;
                n.day.before = Some([t.x, t.y]);
                if t.inside && !self.loot.shelves.is_open(hx, hy, t.piece) {
                    let _ = self.loot.shelves.turn(hx, hy, t.piece);
                    self.npc_rummages(n);
                    self.event(EventKind::Opened, t.front.0, t.front.1, t.z, BY_ANOTHER);
                    n.day.work += SWING_TIME;
                }
            }
            Of::Dead(id, _) => {
                if flat(here, o.spot.at[0], o.spot.at[1]) > loot::BODY_REACH || (o.spot.at[2] - here[2]).abs() > 30.0 {
                    n.day.give_up(o.spot.what, o.spot.id);
                } else if !self.body_in_hand(id) {
                    n.day.task = Task::Search(o);
                    n.day.work = SEARCHES;
                    n.day.before = Some([o.spot.at[0], o.spot.at[1]]);
                    self.npc_rummages(n);
                }
            }
            Of::Gap(g) => {
                let s = structure::stage(g.kind, 0);
                let at = match face(world, &g) {
                    Some(at) => at,
                    None => return,
                };
                // no farther than the player may step off a piece being worked at
                if flat(here, at[0], at[1]) - (g.cut.hi - g.cut.lo) * 0.5 > structure::REACH + structure::LEAVES {
                    n.day.give_up(o.spot.what, o.spot.id);
                } else if affords(&n.bag, &s) {
                    n.day.task = Task::Board(o, 0);
                    n.day.work = s.seconds;
                    n.day.spent = 0.0;
                    n.day.before = Some([at[0], at[1]]);
                    self.npc_brings(at, &s);
                }
            }
            Of::Wood(w) => {
                if meets(world, here, &w, HACKS + ARM, &mut self.npcs.near).is_some() {
                    self.npc_swings(n, o, w);
                } else {
                    n.day.give_up(o.spot.what, o.spot.id);
                }
            }
            Of::House(..) | Of::Post => {}
        }
    }

    // It lifts what it breaks wood with.
    fn npc_swings(&mut self, n: &mut Npc, o: Offer, w: Wood) {
        let with = axe_of(n);
        if n.hands.weapon != with {
            takes(n, with);
        }
        n.hands.swung = 0.0;
        n.day.task = Task::Hack(o);
        n.day.work = weapon::def(with).cooldown.max(0.4) + n.hands.draw;
        n.day.before = Some([w.mid[0], w.mid[1]]);
    }

    // One blow at a piece of furniture, as the player's (survive_break.rs: hit_piece); the next follows until it falls apart, and what is left of it lies there.
    fn npc_hacks(&mut self, world: &mut World, n: &mut Npc, o: Offer, w: Wood) {
        let here = n.place();
        let (stuff, size) = match made_of(w.piece.kind) {
            Some(m) => (m.1, m.2),
            None => return,
        };
        let m = match meets(world, here, &w, HACKS + ARM, &mut self.npcs.near) {
            Some(m) => m,
            None => {
                n.day.give_up(o.spot.what, o.spot.id);
                return;
            }
        };
        let d = flat(here, w.mid[0], w.mid[1]).max(1.0);
        let way = ((w.mid[0] - here[0]) / d, (w.mid[1] - here[1]) / d);
        let at = [here[0] + (w.mid[0] - here[0]) * m.t, here[1] + (w.mid[1] - here[1]) * m.t, w.mid[2]];
        self.event(EventKind::Chop, at[0], at[1], at[2], stuff as f64);
        self.foes.noise(here[0], here[1], here[2], breaking::KNOCK);
        let left = world.hurt_piece(&m, breaking::blow(axe_of(n), stuff, size));
        if left >= 1.0 {
            n.day.give_up(o.spot.what, o.spot.id);
        } else if left > 0.0 {
            self.debris.burst(at, way, 2, 4.0, stuff);
            self.npc_swings(n, o, w);
        } else {
            self.piece_falls(world, &m, stuff, size, way, false);
        }
    }

    // A stage of a piece has been worked through: it goes up, if the opening is still as it was, and costs what it costs the player. With more
    // to hand, the next board follows.
    fn npc_boards(&mut self, world: &mut World, n: &mut Npc, o: Offer, g: Gap, piece: u32) {
        let at = match face(world, &g) {
            Some(at) => at,
            None => return,
        };
        let (spec, still) = match walk_of(world, g.lot) {
            Some(h) => (h.spec, if g.kind == BAR { is_shut(h, &g.cut) && !barred(world, h, &g.cut) } else { !h.window_gone(&g.cut) && !world.boarded(&h.spec, &g.cut) }),
            None => return,
        };
        let stage = if piece == 0 {
            if !still {
                return;
            }
            0
        } else {
            match world.fort(piece).map(|i| world.doors.forts[i]) {
                Some(f) if !f.planned && f.kind == g.kind && f.stage < structure::stages(f.kind) => f.stage,
                _ => return,
            }
        };
        let s = structure::stage(g.kind, stage);
        if !affords(&n.bag, &s) {
            return;
        }
        let mut piece = piece;
        if piece == 0 {
            let low = !(g.cut.side == 0 || g.cut.side == 2);
            let f = Fort { id: 0, lot_x: spec.lcx, lot_y: spec.lcy, kind: g.kind, cut: g.cut, low: low, stage: 0, hp: 0.0, whole: 0.0, planned: false, filled: [0; MAX_PARTS], progress: 0.0, on: false, x: at[0], y: at[1], z: at[2] };
            if !world.add_fort(f) {
                n.day.give_up(o.spot.what, o.spot.id);
                return;
            }
            self.event(EventKind::CraftPlaced, at[0], at[1], at[2], (EVENT + g.kind) as f64);
            piece = world.doors.forts[world.doors.forts.len() - 1].id;
        }
        for k in 0..MAX_PARTS {
            if s.parts[k].count > 0 {
                let _ = n.bag.spend(s.parts[k].item, s.parts[k].count as u32);
            }
        }
        self.fort_raise(world, piece);
        let next = structure::stage(g.kind, stage + 1);
        if structure::goes_on(g.kind, stage + 1) && affords(&n.bag, &next) {
            n.day.task = Task::Board(o, piece);
            n.day.work = next.seconds;
            n.day.spent = 0.0;
            n.day.before = Some([at[0], at[1]]);
            self.npc_brings(at, &next);
        }
    }

    // What it was at has taken its time.
    fn npc_done(&mut self, world: &mut World, n: &mut Npc, task: Task) {
        let here = n.place();
        match task {
            Task::Idle => {}
            Task::Use(what) => {
                if let Some(cell) = n.bag.find(what) {
                    let _ = n.bag.use_at(cell, &mut n.needs);
                    let _ = n.bag.spend(item::EMPTY_BOTTLE, 1); // (it knows no use for one)
                }
            }
            Task::Take(o) => match o.of {
                Of::Ground(id) => {
                    let i = match self.loot.ground.iter().position(|g| g.id == id) {
                        Some(i) => i,
                        None => return,
                    };
                    let s = self.loot.ground[i].stack;
                    if flat(here, self.loot.ground[i].x, self.loot.ground[i].y) > loot::GROUND_REACH || useful(n, s.item) <= 0.0 {
                        return;
                    }
                    // (a pack that is changed lays the old one at the list's end: `i` stays)
                    let got = self.npc_takes(n, s, true);
                    if got == 0 {
                        n.day.give_up(o.spot.what, o.spot.id);
                    } else if got >= s.count {
                        let _ = self.loot.ground.remove(i);
                    } else {
                        self.loot.ground[i].stack.count -= got;
                    }
                }
                Of::Shelf(hx, hy, id) => {
                    let t = match self.loot.shelves.thing(hx, hy, id) {
                        Some(t) => t,
                        None => return,
                    };
                    // (the player may have shut it meanwhile)
                    if (t.inside && !self.loot.shelves.is_open(hx, hy, t.piece)) || useful(n, t.stack.item) <= 0.0 {
                        return;
                    }
                    let got = self.npc_takes(n, t.stack, true);
                    if got == 0 {
                        n.day.give_up(o.spot.what, o.spot.id);
                    } else {
                        let _ = self.loot.shelves.took(hx, hy, id, got);
                    }
                }
                _ => {}
            },
            Task::Search(o) => {
                if let Of::Dead(id, kind) = o.of {
                    if self.body_in_hand(id) {
                        return;
                    }
                    let mut on = self.body_holds(id, kind);
                    let mut no_room: Vec<usize> = Vec::new();
                    let mut took = false;
                    loop {
                        // the most useful first: a gun, and then its rounds are wanted
                        let mut best: Option<usize> = None;
                        let mut most = 0.0;
                        for k in 0..on.len() {
                            let worth = useful(n, on[k].item);
                            if worth > most && !no_room.contains(&k) {
                                most = worth;
                                best = Some(k);
                            }
                        }
                        let k = match best {
                            Some(k) => k,
                            None => break,
                        };
                        // (a dead NPC's gun has its rounds beside it, not in it)
                        let got = self.npc_takes(n, on[k], id & NPC_BODY == 0);
                        took = took || got > 0;
                        if got >= on[k].count {
                            let _ = on.remove(k);
                            no_room.clear();
                        } else {
                            on[k].count -= got;
                            no_room.push(k);
                        }
                    }
                    if took {
                        self.body_keeps(id, on);
                    }
                    if n.day.searched.len() >= KEPT {
                        n.day.searched.remove(0);
                    }
                    n.day.searched.push(id);
                }
            }
            Task::Board(o, piece) => {
                if let Of::Gap(g) = o.of {
                    self.npc_boards(world, n, o, g, piece);
                }
            }
            Task::Hack(o) => {
                if let Of::Wood(w) = o.of {
                    self.npc_hacks(world, n, o, w);
                }
            }
        }
    }

    // Once a step: `act` at the place it has got to, and a bandage or a meal from its bag.
    pub(crate) fn npc_work(&mut self, world: &mut World, n: &mut Npc, c: &Controls) {
        // being hurt or shooting stops it, and so does letting go of `act` at a place
        let off = n.eyes.struck < 0.1 || c.fire;
        let task = n.day.task;
        if let Task::Idle = task {
            if off {
                return;
            }
            if c.hand == Hand::Bandage || c.hand == Hand::Meal {
                if let Some((what, seconds)) = self.npc_picks(n, c.hand) {
                    n.day.task = Task::Use(what);
                    n.day.work = seconds;
                    return;
                }
            }
            if c.act && n.going.there {
                if let Some(o) = n.going.goal.and_then(|g| n.day.offered(g.what, g.id)) {
                    self.npc_begins(world, n, o);
                }
            }
            return;
        }
        let held = match task {
            Task::Use(_) => !c.sprint, // (whoever would rather run than eat drops it)
            _ => c.act,
        };
        if off || !held {
            n.day.stop();
            return;
        }
        n.day.work -= STEP;
        n.day.worked = n.age;
        if let Task::Board(o, piece) = task {
            if let Of::Gap(g) = o.of {
                // the hammer is heard
                let before = n.day.spent;
                n.day.spent += STEP;
                if (n.day.spent / structure::TICK).floor() > (before / structure::TICK).floor() {
                    if let Some(at) = face(world, &g) {
                        let stage = world.fort(piece).map_or(0, |i| world.doors.forts[i].stage);
                        self.foes.noise(at[0], at[1], at[2], structure::stage(g.kind, stage).noise);
                        self.event(EventKind::CraftTick, at[0], at[1], at[2], (EVENT + g.kind) as f64);
                    }
                }
            }
        }
        if n.day.work > 1.0e-9 {
            return;
        }
        n.day.stop();
        self.npc_done(world, n, task);
        // a done errand is offered no more: the next asking sees anew what there is
        if let Task::Idle = n.day.task {
            if let Task::Take(o) | Task::Search(o) | Task::Board(o, _) | Task::Hack(o) = task {
                n.day.offers.retain(|q| q.spot.what != o.spot.what || q.spot.id != o.spot.id);
            }
        }
    }

    // It has just died: what it carried can be found on it, the rounds in its guns beside them.
    pub(crate) fn npc_leaves(&mut self, n: &mut Npc) {
        n.day.stop();
        n.day.offers.clear();
        let mut left: Vec<Stack> = Vec::new();
        let mut guns: Vec<u8> = Vec::new();
        for e in n.bag.list.iter() {
            loot::put_in(&mut left, Stack { item: e.item, count: e.count });
            if let Some(w) = gun_of(e.item) {
                if !guns.contains(&w) {
                    guns.push(w);
                }
            }
        }
        for w in guns {
            let rounds = n.hands.loaded[w as usize];
            if rounds > 0 {
                loot::put_in(&mut left, Stack { item: weapon::def(w).ammo, count: rounds });
            }
        }
        n.day.left = left;
    }
}
