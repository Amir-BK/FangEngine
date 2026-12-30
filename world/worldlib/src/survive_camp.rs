// survive_camp - what was crafted to stand in the world (docs/design/player-building.md, tier 2), once it stands there: a crate that things
// are kept in, a barrel that the rain fills, and for each kind where there is room for it, that nobody walks through what is solid, that
// zombies beat on what keeps them from somebody, and that it can be taken apart again. The things themselves are survive_craft.rs's
// CraftProps, found here by their number; the solid ones are in Blocks::camp, where whoever walks or drives meets them. A crate's window
// is the one of a garment that lies open (survive_bag.rs). Rules: survival::camp. Ours, not ZombieGame's.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_ENAMEL, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, TWO_PI};
use survival::bag::{Entry, Stack, SHOWN};
use survival::breaking;
use survival::camp;
use survival::craft::{self, Output, MAX_PARTS, PROP_BARREL, PROP_CRATE, PROP_WORKBENCH};
use survival::door;
use survival::item;
use survival::needs;

use crate::character::BODY_RADIUS;
use crate::collide::sight_enter;
use crate::digest::Mix;
use crate::obstacle::{Obstacle, KIND_CAMP};
use crate::shapes::prism;
use crate::solids::{face, shell, Here};
use crate::survive::{EventKind, Step, Survival};
use crate::survive_craft::{Blueprint, CraftProp};
use crate::survive_foes::wall_radius;
use crate::survive_harm::By;
use crate::survive_loot::{slab, Ground};
use crate::world::World;

const IN_CRATE: u32 = 1 << 30; // the bit that a crate's number has in Loot::shown, and that of a thing on the ground has not
const TRIED: [f64; 3] = [66.0, 54.0, 44.0]; // how far ahead a thing is put: farther off first
const STEEP: f64 = 30.0; // no higher or lower than this from where one stands
const LEAVES: f64 = 15.0; // units beyond its reach at which work on it, or its window, ends
const TICK: f64 = 0.5; // seconds between the sounds of taking it apart
const TOUCH: f64 = 8.0; // a zombie this near to a thing is up against it
const TOLD_FROM: f64 = 400.0; // the screen tells of blows on it this near
const SEEN_FROM: f64 = 1500.0; // the water in a barrel

// What is in a thing.
pub struct Store {
    pub id: u32,    // the CraftProp's
    pub water: f64, // drinks, in a barrel
    pub g: Ground,  // a crate's things, as if it were a pack that lies there
}

struct Work {
    id: u32,
    done: f64, // seconds
}

pub struct Camp {
    pub stores: Vec<Store>,
    pub thumps: Vec<(u32, f64)>, // blows of zombies in this step: on which thing, and how much
    pub aside: bool, // a thing on the ground is looked at: E is for that
    near: Option<u32>, // what B would take apart
    work: Option<Work>,
    lure: f64, // seconds until the next look at a fire
}

pub fn store_for(p: &CraftProp) -> Store {
    Store { id: p.id, water: 0.0, g: Ground { id: IN_CRATE | p.id, x: p.x, y: p.y, z: p.z, stack: Stack { item: camp::CRATE_AS, count: 1 }, cargo: Vec::new() } }
}

fn holds(kind: u8) -> bool {
    kind == PROP_CRATE || kind == PROP_BARREL
}

impl Camp {
    pub fn new() -> Camp {
        Camp { stores: Vec::new(), thumps: Vec::new(), aside: false, near: None, work: None, lure: 0.0 }
    }

    pub fn store_of(&self, id: u32) -> Option<usize> {
        self.stores.iter().position(|s| s.id == id)
    }

    // The store of the thing that has this number now (0: it found no room).
    pub fn put(&mut self, id: u32, store: Store) {
        if id != 0 {
            let mut s = store;
            s.id = id;
            s.g.id = IN_CRATE | id;
            self.stores.push(s);
        }
    }

    // What is in thing `p` of another life goes on in this one, where it has the number `id`.
    pub fn carry(&mut self, old: &Camp, p: &CraftProp, id: u32) {
        if let Some(k) = old.store_of(p.id) {
            let mut s = store_for(p);
            s.water = old.stores[k].water;
            for e in old.stores[k].g.cargo.iter() {
                s.g.cargo.push(*e);
            }
            self.put(id, s);
        }
    }

    pub fn mix(&self, m: &mut Mix) {
        for s in self.stores.iter() {
            m.word(s.id as u64);
            m.long(s.water);
            for e in s.g.cargo.iter() {
                m.word(e.item as u64);
                m.word(e.count as u64);
                m.word(((e.x as u64) << 8) | (e.y as u64));
            }
        }
    }
}

fn apart(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).sqrt()
}

// The solid part of one; None: bodies go through it.
fn solid_of(kind: u8, x: f64, y: f64, z: f64, yaw: f32) -> Option<Obstacle> {
    let (hu, hv, high) = camp::solid(kind)?;
    let mut o = Obstacle::new(KIND_CAMP);
    o.x = x;
    o.y = y;
    o.ux = cos(yaw) as f64;
    o.uy = -(sin(yaw) as f64);
    o.hu = hu;
    o.hv = hv;
    o.z0 = z;
    o.top = z + high;
    Some(o)
}

// How far a point is from the footprint, and the way there.
pub(crate) fn gap_to(o: &Obstacle, x: f64, y: f64) -> (f64, f64, f64) {
    let (dx, dy) = (x - o.x, y - o.y);
    let (lu, lv) = (dx * o.ux + dy * o.uy, -dx * o.uy + dy * o.ux);
    let (eu, ev) = (lu.max(-o.hu).min(o.hu) - lu, lv.max(-o.hv).min(o.hv) - lv);
    ((eu * eu + ev * ev).sqrt(), eu * o.ux - ev * o.uy, eu * o.uy + ev * o.ux)
}

impl World {
    // The solid thing a zombie at `at` is up against on its way (dx, dy).
    pub fn camp_ahead(&self, at: [f64; 3], r: f64, dx: f64, dy: f64) -> Option<u32> {
        let mut near = r + TOUCH;
        let mut found = None;
        for (id, o) in self.blocks.camp.iter() {
            if !o.blocks_at(at[2]) || at[2] + 60.0 < o.z0 {
                continue;
            }
            let (gap, gx, gy) = gap_to(o, at[0], at[1]);
            if gap > near || (gap > 1.0e-6 && (gx * dx + gy * dy) / gap < door::BASH_AHEAD) {
                continue;
            }
            near = gap;
            found = Some(*id);
        }
        found
    }

    // The first one on the line from a to b in plan, for who strikes from `feet`, and how far along it is.
    pub fn camp_met(&self, a: [f64; 3], b: [f64; 3], feet: f64) -> Option<(f64, u32)> {
        let mut best: Option<(f64, u32)> = None;
        for (id, o) in self.blocks.camp.iter() {
            if o.top < feet + 4.0 || o.z0 > feet + 60.0 {
                continue;
            }
            let mut q = *o;
            q.z0 = -1.0e6;
            q.top = 1.0e6;
            let t = sight_enter(&q, a, [b[0] - a[0], b[1] - a[1], 0.0], false);
            if t <= 1.0 && best.map_or(true, |m| t < m.0) {
                best = Some((t, *id));
            }
        }
        best
    }
}

impl Survival {
    // ---- where one is put

    // The place for one on the ground before the player.
    pub fn camp_spot(&mut self, world: &World, kind: u8, outdoors: bool) -> Result<[f64; 3], &'static str> {
        if self.craft.props.len() >= craft::MAX_PROPS {
            return Err(craft::PROPS_FULL);
        }
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let (fx, fy) = (-(sin(self.gaze) as f64), -(cos(self.gaze) as f64));
        let (ux, uy) = (cos(self.gaze) as f64, -(sin(self.gaze) as f64));
        let (hu, hv, _high) = camp::solid(kind).unwrap_or((14.0, 14.0, 10.0));
        let mut why = "No room for it here";
        for d in TRIED {
            let (x, y) = (px + fx * d, py + fy * d);
            let z = world.stand(x, y, pz);
            if (z - pz).abs() > STEEP || world.sight_blocked([px, py, pz + 40.0], [x, y, z + 20.0], &mut self.scratch).is_some() {
                continue;
            }
            // nothing else is there, along all of its length
            let mut free = true;
            for side in [-1.0, 0.0, 1.0] {
                let (sx, sy) = (x + ux * (hu - hv) * side, y + uy * (hu - hv) * side);
                let (mut qx, mut qy) = (sx, sy);
                if world.collide_solid(&mut qx, &mut qy, hv, z, &mut self.scratch) && apart(qx, qy, sx, sy) > 0.5 {
                    free = false;
                }
            }
            for p in self.craft.props.iter() {
                if apart(p.x, p.y, x, y) < hv + 12.0 && (p.z - z).abs() < STEEP {
                    free = false;
                }
            }
            for b in self.craft.blueprints.iter() {
                if apart(b.x, b.y, x, y) < hv + 12.0 && (b.z - z).abs() < STEEP {
                    free = false;
                }
            }
            if !free {
                continue;
            }
            // nor in the way of who climbs a ladder
            if let Some(o) = solid_of(kind, x, y, z, self.gaze) {
                if world.ladder_barred(x, y, z, o.top, &|px, py| gap_to(&o, px, py).0) {
                    why = "A ladder is there";
                    continue;
                }
            }
            if outdoors && world.indoors(x, y, z + 30.0) {
                why = "Must be placed outdoors";
                continue;
            }
            return Ok([x, y, z]);
        }
        Err(why)
    }

    // Does somebody stand where a solid thing is about to be?
    pub fn camp_crowded(&self, bp: &Blueprint) -> bool {
        let o = match craft::def(bp.recipe).out {
            Output::Prop(kind) => solid_of(kind, bp.x, bp.y, bp.z, bp.yaw),
            _ => None,
        };
        let o = match o {
            Some(o) => o,
            None => return false,
        };
        if o.blocks_at(self.player.z) && self.player.z + 60.0 > o.z0 && gap_to(&o, self.player.x, self.player.y).0 < BODY_RADIUS - 1.0 {
            return true;
        }
        self.foes.list.iter().any(|z| z.alive() && o.blocks_at(z.z) && z.z + 60.0 > o.z0 && gap_to(&o, z.x, z.y).0 < wall_radius(z.kind) - 1.0)
    }

    // ---- what one can do with it

    // The nearest one before the player: that E is for (`use_it`), or any. Not one behind a wall.
    pub fn camp_near(&mut self, world: &World, use_it: bool) -> Option<u32> {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let (fx, fy) = (-(sin(self.gaze) as f64), -(cos(self.gaze) as f64));
        let mut best: Option<(f64, u32)> = None;
        for k in 0..self.craft.props.len() {
            let p = self.craft.props[k];
            let d = apart(px, py, p.x, p.y);
            if (use_it && !camp::used(p.kind)) || d > craft::REACH || (p.z - pz).abs() > 50.0 {
                continue;
            }
            let dot = if d > 1.0 { ((p.x - px) * fx + (p.y - py) * fy) / d } else { 1.0 };
            // (what one faces goes before what is nearer but beside; of a lamp and the bench it is on, the lamp)
            let score = d + (1.0 - dot) * 300.0 - (p.z - pz) * 0.05;
            if (dot < 0.3 && d > 36.0) || best.map_or(false, |b| score >= b.0) {
                continue;
            }
            if world.sight_blocked([px, py, pz + 40.0], [p.x, p.y, p.z + 14.0], &mut self.scratch).is_none() {
                best = Some((score, p.id));
            }
        }
        best.map(|b| b.1)
    }

    // The store of the crate that has slot k of what the window shows (Loot::shown); None: a garment has it, or nothing.
    pub fn crate_at(&self, k: usize) -> Option<usize> {
        let id = *self.loot.shown.get(k)?;
        if id & IN_CRATE == 0 || id >= IN_CRATE * 2 {
            return None;
        }
        self.camp.store_of(id & (IN_CRATE - 1))
    }

    // The store of the crate that is open. It has the first slot, and is open for as long as the bag is.
    pub fn crate_open(&self) -> Option<usize> {
        if self.bag_open { self.crate_at(0) } else { None }
    }

    pub fn crate_near(&self, g: &Ground) -> bool {
        apart(g.x, g.y, self.player.x, self.player.y) <= craft::REACH + LEAVES && (g.z - self.player.z).abs() < 50.0
    }

    // E at a crate or a barrel.
    pub fn camp_use(&mut self, p: CraftProp) {
        let k = match self.camp.store_of(p.id) {
            Some(k) => k,
            None => return,
        };
        if p.kind == PROP_CRATE {
            self.close_container();
            // (the window was shut, so no cell of it means anything yet; what lies near by comes into the other slots)
            self.loot.shown = [0; SHOWN];
            self.loot.shown[0] = IN_CRATE | p.id;
            self.bag_open = true;
            self.event(EventKind::Opened, p.x, p.y, p.z, 1.0);
            return;
        }
        // (what one carries is filled first: who is thirsty can drink from that, and there is no other way to say which)
        let full = if self.camp.stores[k].water >= camp::BOTTLE { self.bag.to_fill() } else { None };
        if let Some((cell, what)) = full {
            self.camp.stores[k].water -= camp::BOTTLE;
            self.bag.turn_into(cell, what);
            self.event(EventKind::PickedUp, p.x, p.y, p.z + 30.0, what as f64);
        } else if self.camp.stores[k].water < 1.0 {
            self.fort_say("The rain fills it");
        } else if self.needs.water > needs::MAX - camp::DRINK * 0.25 {
            self.fort_say("You are not thirsty");
        } else {
            self.camp.stores[k].water -= 1.0;
            self.needs.water = (self.needs.water + camp::DRINK).min(needs::MAX);
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            self.event(EventKind::Used, x, y, z, item::WATER as f64);
        }
    }

    pub fn camp_words(&self, p: &CraftProp) -> String {
        let k = self.camp.store_of(p.id);
        if p.kind == PROP_CRATE {
            let n = k.map_or(0, |k| self.camp.stores[k].g.cargo.len());
            return if n == 0 { "Open the crate (empty)".to_string() } else { format!("Open the crate ({} inside)", n) };
        }
        let water = k.map_or(0.0, |k| self.camp.stores[k].water);
        if let (Some((cell, _)), true) = (self.bag.to_fill(), water >= camp::BOTTLE) {
            let what = if self.bag.get(cell).map_or(false, |e| e.item == item::EMPTY_BOTTLE) { "bottle" } else { "canteen" };
            return format!("Fill the {} ({} of {})", what, water.floor(), camp::BARREL_HOLDS);
        }
        if water < 1.0 { "Rain barrel: no water yet".to_string() } else { format!("Drink rain water ({} of {})", water.floor(), camp::BARREL_HOLDS) }
    }

    // B was pressed, and it was for no door. True if it was for one of these.
    pub fn camp_key(&mut self) -> bool {
        if self.door.is_some() || self.ui_open() || self.loot.search.is_some() || self.camp.work.is_some() {
            return false;
        }
        let id = match self.camp.near {
            Some(id) => id,
            None => return false,
        };
        if self.camp_full(id) {
            self.fort_say("Empty the crate to take it down");
            return true;
        }
        self.camp.work = Some(Work { id: id, done: 0.0 });
        true
    }

    // Is something in it?
    fn camp_full(&self, id: u32) -> bool {
        self.camp.store_of(id).map_or(false, |k| self.camp.stores[k].g.cargo.len() > 0)
    }

    pub fn camp_progress(&self) -> Option<(f64, &'static str)> {
        self.camp.work.as_ref().map(|w| ((w.done / camp::TAKE_APART).min(1.0), "taking it down"))
    }

    pub fn camp_prompt(&self) -> Option<String> {
        if self.dead || self.door.is_some() || self.ui_open() {
            return None;
        }
        let p = self.craft.prop(self.camp.near?)?;
        // (not offered while something is in it; who presses B all the same is told why)
        if self.camp_full(p.id) {
            return None;
        }
        Some(format!("Hold B: take down {}", camp::word(p.kind)))
    }

    // Runs once a step, after the hands have done all else. `able`: on foot, with the hands free. `held`: B is down.
    pub fn camp_step(&mut self, s: &Step, world: &mut World, able: bool, held: bool) {
        // each has its store, and each store its thing
        for k in 0..self.craft.props.len() {
            let p = self.craft.props[k];
            if holds(p.kind) && self.camp.store_of(p.id).is_none() {
                self.camp.stores.push(store_for(&p));
            }
        }
        let mut k = 0;
        while k < self.camp.stores.len() {
            let there = match self.craft.prop(self.camp.stores[k].id) {
                Some(p) => holds(p.kind),
                None => false,
            };
            if there {
                k += 1;
            } else {
                let _ = self.camp.stores.remove(k);
            }
        }
        // rain, but not under a roof
        if self.rain > 0.0 {
            for k in 0..self.camp.stores.len() {
                let (id, x, y, z) = (self.camp.stores[k].id, self.camp.stores[k].g.x, self.camp.stores[k].g.y, self.camp.stores[k].g.z);
                if self.craft.prop(id).map_or(false, |p| p.kind == PROP_BARREL) && !world.sheltered(x, y, z + 40.0) {
                    self.camp.stores[k].water = camp::rained(self.camp.stores[k].water, self.rain, s.dt);
                }
            }
        }
        // a fire is seen from far off by night
        self.camp.lure -= s.dt;
        if self.camp.lure <= 0.0 {
            self.camp.lure = camp::LURE_EVERY;
            if self.clock.is_night() {
                for k in 0..self.craft.props.len() {
                    let p = self.craft.props[k];
                    if p.kind == craft::PROP_CAMPFIRE && p.on && !world.indoors(p.x, p.y, p.z + 30.0) {
                        self.foes.noise(p.x, p.y, p.z, camp::LURE);
                    }
                }
            }
        }
        self.camp.near = if able && !self.dead && self.door.is_none() { self.camp_near(world, false) } else { None };
        self.blaze_douse(s, world, able);
        self.camp_work(s, able, held);
        self.camp_solids(world);
    }

    // What is solid of them is in everybody's way.
    fn camp_solids(&self, world: &mut World) {
        world.blocks.camp.clear();
        for p in self.craft.props.iter() {
            if let Some(o) = solid_of(p.kind, p.x, p.y, p.z, p.yaw) {
                world.blocks.camp.push((p.id, o));
            }
        }
    }

    // The taking apart, while the key is held.
    fn camp_work(&mut self, s: &Step, able: bool, held: bool) {
        let w = match self.camp.work.take() {
            Some(w) => w,
            None => return,
        };
        let i = match self.craft.props.iter().position(|p| p.id == w.id) {
            Some(i) => i,
            None => return,
        };
        let p = self.craft.props[i];
        let (px, py) = (self.player.x, self.player.y);
        let struck = self.events.iter().any(|e| e.kind == EventKind::Hurt && (e.x != px || e.y != py));
        if struck || !able || !held || self.dead || self.ui_open() || apart(px, py, p.x, p.y) > craft::REACH + LEAVES {
            return;
        }
        let done = w.done + s.dt;
        if (done / TICK).floor() > (w.done / TICK).floor() {
            self.foes.noise(p.x, p.y, p.z, camp::TAKE_HEARD);
            self.event(EventKind::CraftTick, p.x, p.y, p.z, camp::recipe_of(p.kind).unwrap_or(0) as f64);
        }
        if done < camp::TAKE_APART - 1.0e-9 {
            self.camp.work = Some(Work { id: w.id, done: done });
            return;
        }
        let _ = self.craft.props.remove(i);
        self.camp_spill(&p);
        self.camp_lower(&p);
        let gives = camp::gives(p.kind, p.hp, p.age);
        for k in 0..MAX_PARTS {
            self.fort_give(gives[k].0, gives[k].1);
        }
        self.foes.forget_ways();
        self.event(EventKind::CraftRefund, p.x, p.y, p.z, camp::recipe_of(p.kind).unwrap_or(0) as f64);
    }

    // What was made on a bench that is gone, or planned there, is on the ground.
    fn camp_lower(&mut self, p: &CraftProp) {
        if p.kind != PROP_WORKBENCH {
            return;
        }
        let on = |x: f64, y: f64, z: f64| apart(x, y, p.x, p.y) < 30.0 && z > p.z + 10.0 && z < p.z + 50.0;
        for q in self.craft.props.iter_mut() {
            if on(q.x, q.y, q.z) {
                q.z = p.z;
            }
        }
        for b in self.craft.blueprints.iter_mut() {
            if on(b.x, b.y, b.z) {
                b.z = p.z;
            }
        }
    }

    // What was in one that is gone lies where it stood.
    pub(crate) fn camp_spill(&mut self, p: &CraftProp) {
        let k = match self.camp.store_of(p.id) {
            Some(k) => k,
            None => return,
        };
        if self.loot.shown[0] == IN_CRATE | p.id {
            self.loot.shown[0] = 0;
            self.bag_open = false;
        }
        let s = self.camp.stores.remove(k);
        let mut n = 0;
        // (of what burns with its crate only every third thing is left)
        let burnt = self.breaking.by == Some(By::Fire);
        for e in s.g.cargo.iter().step_by(if burnt { 3 } else { 1 }) {
            let one: [Entry; 1] = [*e];
            let turn = (n as f32) * 2.4;
            let far = 6.0 + (n as f64) * 0.8;
            self.drop_parted(&one, p.x + (cos(turn) as f64) * far, p.y + (sin(turn) as f64) * far, p.z);
            n += 1;
        }
    }

    // ---- how it is broken

    // The blows zombies landed on them in this step.
    pub fn thump_camp(&mut self, world: &mut World) {
        for n in 0..self.camp.thumps.len() {
            let (id, damage) = self.camp.thumps[n];
            self.camp_wear(world, id, damage);
        }
        self.camp.thumps.clear();
    }

    // The player's own.
    pub fn camp_hack(&mut self, world: &mut World, id: u32, w: u8, at: [f64; 3], way: (f64, f64)) {
        let kind = match self.craft.prop(id) {
            Some(p) => p.kind,
            None => return,
        };
        self.fight.mark(at, false);
        self.loud(breaking::KNOCK);
        let (stuff, size) = camp::stuff(kind);
        let part = breaking::blow(w, stuff, size);
        if part <= 0.0 {
            self.event(EventKind::Chop, at[0], at[1], at[2], stuff as f64);
            self.tell(stuff, 1.0, true);
            self.breaking.named = camp::word(kind);
            return;
        }
        self.debris.burst(at, way, 2, 4.0, stuff);
        self.camp_wear(world, id, part * camp::bears(kind));
    }

    // Thing `id` has burnt.
    pub(crate) fn camp_burns(&mut self, world: &mut World, id: u32) {
        let left = self.craft.prop(id).map_or(0.0, |p| p.hp);
        self.breaking.by = Some(By::Fire);
        self.camp_wear(world, id, left + 1.0);
        self.breaking.by = None;
    }

    // Takes so much of what thing `id` bears; at nothing it is gone, and what was in it lies there.
    pub(crate) fn camp_wear(&mut self, world: &mut World, id: u32, damage: f64) {
        // (one blow may have broken it before the next lands)
        let i = match self.craft.props.iter().position(|p| p.id == id) {
            Some(i) => i,
            None => return,
        };
        let p = self.craft.props[i];
        let (stuff, size) = camp::stuff(p.kind);
        let left = if p.hp - damage < 1.0e-6 { 0.0 } else { p.hp - damage };
        if self.breaking.by != Some(By::Fire) {
            self.event(EventKind::Chop, p.x, p.y, p.z + 14.0, stuff as f64);
        }
        if apart(p.x, p.y, self.player.x, self.player.y) < TOLD_FROM {
            self.tell(stuff, left / camp::bears(p.kind), false);
            self.breaking.named = camp::word(p.kind);
        }
        self.craft.props[i].hp = left;
        if left > 0.0 {
            return;
        }
        let _ = self.craft.props.remove(i);
        self.camp_spill(&p);
        self.camp_lower(&p);
        self.camp_solids(world);
        self.debris.burst([p.x, p.y, p.z + 14.0], (0.0, 0.0), 8, 12.0, stuff);
        self.gone(stuff, size, [p.x, p.y, p.z + 14.0]);
        self.leave(world, stuff, 1.0, p.x, p.y, p.z + 2.0);
        self.foes.forget_ways();
    }

    // ---- how it looks

    // The water in the barrels.
    pub fn camp_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        let was = out.mat;
        out.mat = MAT_PLAIN;
        for s in self.camp.stores.iter() {
            if s.water > 0.05 && apart(s.g.x, s.g.y, self.player.x, self.player.y) < SEEN_FROM {
                prism(out, s.g.x - ox, s.g.y - oy, s.g.z + 2.0, INNER, 1.0 + 28.0 * s.water / camp::BARREL_HOLDS, STAVES, true, Color::rgb(74, 112, 128));
            }
        }
        out.mat = was;
    }
}

const STAVES: usize = 18;
const INNER: f64 = 9.8;

// A crate or a barrel at (x, y) of the batch.
pub fn draw_prop(out: &mut Batch, kind: u8, x: f64, y: f64, z: f64, yaw: f32) {
    let wood = Color::rgb(146, 104, 62);
    let pale = Color::rgb(168, 124, 78);
    let dark = Color::rgb(98, 68, 40);
    out.mat = MAT_WOOD;
    if kind == PROP_CRATE {
        let turn = -yaw; // (slab turns the other way than a gaze does)
        slab(out, x, y, z + 1.5, turn, 0.0, 37.0, 23.0, 19.5, wood);
        slab(out, x, y, z + 21.0, turn, 0.0, 40.0, 26.0, 2.6, pale);
        for k in [-1.0, 1.0] {
            slab(out, x, y, z, turn, k * 17.6, 4.0, 25.0, 21.0, dark);
        }
        slab(out, x, y, z + 9.0, turn, 0.0, 37.6, 24.2, 3.0, pale);
        out.mat = MAT_PLAIN;
        return;
    }
    // a rain barrel: staves that bulge, tarred seams, four hoops, open at the top, a dipper on its rim
    let h = Here::new(x, y, z, cos(yaw) as f64, sin(yaw) as f64);
    let high: f64 = 33.0;
    let line: [(f64, f64); 7] = [(0.0, 10.4), (5.0, 11.4), (11.0, 12.1), (16.5, 12.35), (22.0, 12.1), (28.0, 11.4), (high, 10.7)];
    let at = |r: f64, t: f32, up: f64| h.at(r * cos(t) as f64, r * sin(t) as f64, up);
    let seam = Color::rgb(58, 46, 36);
    let shades = [1.0f32, 0.86, 1.08, 0.94, 0.8, 1.03, 0.9];
    for k in 0..STAVES {
        let one = TWO_PI / (STAVES as f32);
        let (t0, t1, t2) = (one * k as f32, one * (k as f32 + 0.93), one * (k as f32 + 1.0));
        let col = Color::rgb(124, 98, 70).scaled(shades[(k * 3) % 7]);
        let top = high - [0.0, 0.35, 0.1, 0.5, 0.2][k % 5];
        for i in 0..line.len() - 1 {
            let ((h0, r0), (h1, r1)) = (line[i], line[i + 1]);
            let h1 = h1.min(top);
            let mid = h.at(0.0, 0.0, (h0 + h1) * 0.5);
            face(out, [at(r0, t0, h0), at(r0, t1, h0), at(r1, t1, h1), at(r1, t0, h1)], mid, col);
            face(out, [at(r0, t1, h0), at(r0, t2, h0), at(r1, t2, h1), at(r1, t1, h1)], mid, seam);
        }
        // its upper end, and inside down to the bottom
        let mid = h.at(0.0, 0.0, 10.0);
        face(out, [at(INNER + 0.1, t0, top), at(INNER + 0.1, t2, top), at(10.7, t2, top), at(10.7, t0, top)], mid, col.scaled(1.12));
        let far = at(40.0, (t0 + t2) * 0.5, 15.0);
        face(out, [at(INNER + 0.1, t0, 1.0), at(INNER + 0.1, t2, 1.0), at(INNER + 0.1, t2, top), at(INNER + 0.1, t0, top)], far, col.scaled(0.5));
    }
    h.lathe(out, 0.0, 0.0, &[(INNER, 0.6), (INNER, 1.5)], STAVES, Color::rgb(66, 52, 40));
    out.mat = MAT_ENAMEL;
    let rust = Color::rgb(92, 78, 68);
    for (i, up) in [2.2, 8.6, 23.0, 29.4].iter().enumerate() {
        // the hoop lies on the staves: as wide as they are at its two edges
        let wide = |a: f64| {
            let mut r = line[0].1;
            for j in 0..line.len() - 1 {
                if a >= line[j].0 {
                    r = line[j].1 + (line[j + 1].1 - line[j].1) * (a - line[j].0) / (line[j + 1].0 - line[j].0);
                }
            }
            r
        };
        let ring = |a: f64, over: f64| h.ring(0.0, 0.0, a, wide(a) + over, wide(a) + over, STAVES * 2);
        shell(out, &vec![ring(*up, -0.2), ring(*up, 0.28), ring(up + 1.9, 0.28), ring(up + 1.9, -0.2), ring(*up, -0.2)], false, false, rust.scaled([1.0f32, 0.88, 1.1, 0.94][i]));
        // the rivets where its ends meet
        let side = h.moved(0.0, 0.0, 0.0, 0.5 + 1.4 * i as f64);
        for w in [-0.6, 0.6] {
            let r = wide(up + 0.95) + 0.2;
            side.block(out, r, r + 0.3, w - 0.22, w + 0.22, up + 0.73, up + 1.17, rust.scaled(0.7));
        }
    }
    // the dipper: its cup outside, its handle over the rim
    let cup = Color::rgb(142, 148, 140);
    let d = h.moved(0.0, 0.0, 0.0, 1.05);
    d.bar(out, &[[9.4, 0.0, 30.6], [10.2, 0.0, 33.6], [11.6, 0.0, 33.4], [13.0, 0.0, 27.0], [13.2, 0.0, 22.5]], 0.24, 5, cup.scaled(0.8));
    d.lathe(out, 15.0, 0.0, &[(1.5, 18.6), (1.9, 19.0), (2.1, 22.4), (2.25, 22.5), (1.95, 22.3), (1.7, 19.4)], 12, cup);
    out.mat = MAT_PLAIN;
}
