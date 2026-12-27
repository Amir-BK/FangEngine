// survive_collapse - what a house that gives way does in survival (docs/design/destruction.md, "Houses"): it groans while it still stands and cracks when too
// little of it holds. Which house it is and where its rubble lies: ruins.rs; the numbers: survival::collapse; where its pieces go: survive_break.rs. A world
// in which no house loses a piece is as it was. Ours, not ZombieGame's.

use survival::bag::{Entry, Stack};
use survival::blast;
use survival::breaking;
use survival::building;
use survival::collapse;
use survival::craft::{self, Output};
use survival::foe;
use survival::item::ItemId;
use survival::loot;
use survival::npcio::{Controls, GO_ON, TURN};
use survival::timber;
use fang::math::atan2;
use worldgen::edits;

use crate::character::{wrap_angle, Character};
use crate::digest::Mix;
use crate::housechange;
use crate::housewalk::{to_world, HouseWalk};
use crate::ruins::{self, Ruin};
use crate::shelves::house_key;
use crate::survive::{Blow, EventKind, Survival};
use crate::survive_foes::Zombie;
use crate::survive_timber;
use crate::survive_npcs::{Npc, Spot};
use crate::things;
use crate::town::{self, HouseSpec};
use crate::world::World;

// How somebody is under a house that comes down.
pub const CLEAR: u8 = 0;
pub const INSIDE: u8 = 1;  // in it: within its footprint and below its eaves
pub const ON_TOP: u8 = 2;  // on its roof

// Where (x, y) with the feet at z is of this house; `margin` is how far out of the walls still counts.
pub(crate) fn under(s: &HouseSpec, x: f64, y: f64, z: f64, margin: f64) -> u8 {
    if !housechange::over(s, x, y, margin) || z < s.base - 100.0 {
        CLEAR
    } else if z < s.top() - 10.0 {
        INSIDE
    } else if z < s.top() + town::far_rise(s) + 30.0 {
        ON_TOP
    } else {
        CLEAR
    }
}

const MOST_STACKS: usize = 16; // that lie in the rubble of what was in a house
const OUT_OF_STUBS: f64 = 24.0; // from the walls, where nothing of them stands on

const KEEPS_OFF: f64 = 150.0; // NPCs do not stay nearer to the walls of a house that cracks or comes down
const RUNS_TO: f64 = 250.0;   // and run so far from them
const NOTICES_LIT: f64 = 420.0; // a lit thing this near is noticed, if it is seen or beeps,
const LIES_FIRST: f64 = 0.5; // when it has lain so long,
const RUNS_FROM: f64 = 460.0; // and they run this far from it
pub(crate) const FLEES_IT: u8 = 250; // what their way is for then (none of npcio's places)

// Of a house that is on its way down: whom it has hurt already, so that nobody is hurt again when it lies, and what will lie in its rubble then.
struct Falling {
    lot: (f64, f64),
    player: bool,
    npcs: Vec<u32>,
    stacks: Vec<(Stack, Vec<Entry>)>,
}

// What survival keeps of the houses that give way.
pub struct Collapses {
    asked: Vec<(f64, f64)>,        // the lots of the houses that lost a piece of the ground floor's outer wall in this step,
    groaned: Vec<(f64, f64, f64)>, // of those that have groaned the lot, and when it was last heard (Survival::seconds),
    pub first: Option<(f64, f64)>, // and the middle of one that groans for the first time in this step,
    pub tree_on_it: bool,          // with a tree lying on it,
    falling: Vec<Falling>,         // and those that are on their way down
}

impl Collapses {
    pub fn new() -> Collapses {
        Collapses { asked: Vec::new(), groaned: Vec::new(), first: None, tree_on_it: false, falling: Vec::new() }
    }

    // For Game::fingerprint. (Nothing while no house has groaned or is on its way down.)
    pub(crate) fn mix(&self, m: &mut Mix) {
        for g in self.groaned.iter() {
            m.long(g.0);
            m.long(g.1);
            m.long(g.2);
        }
        for f in self.falling.iter() {
            m.long(f.lot.0);
            m.long(f.lot.1);
            m.flag(f.player);
            for id in f.npcs.iter() {
                m.int(*id as i64);
            }
            for s in f.stacks.iter() {
                m.stack(&s.0);
            }
        }
    }

    // A piece that helps to hold up the house of this lot has gone, or what lies on it is another.
    pub(crate) fn lost(&mut self, lot_x: f64, lot_y: f64) {
        if !self.asked.iter().any(|a| a.0 == lot_x && a.1 == lot_y) {
            self.asked.push((lot_x, lot_y));
        }
    }
}

impl Survival {
    // Where the nearest lit thing lies that `n` gets away from: one that has lain there half a second, near enough, and seen or heard to beep. Who
    // runs already does not have to see it again.
    fn npc_minds_lit(&mut self, world: &World, n: &Npc, fleeing: bool) -> Option<[f64; 3]> {
        let p = n.place();
        let eye = n.eye();
        let mut best: Option<(f64, [f64; 3])> = None;
        for k in 0..self.blasts.lit.len() {
            let l = self.blasts.lit[k];
            // (a pump, a car or a wreck that is about to go up is not seen to be)
            if l.lies < LIES_FIRST || l.kind == blast::FUEL || l.kind == blast::CRASH {
                continue;
            }
            let d = (l.at[0] - p[0]).hypot(l.at[1] - p[1]);
            if d >= if fleeing { RUNS_FROM + 60.0 } else { NOTICES_LIT } || best.map_or(false, |b| d >= b.0) {
                continue;
            }
            let beeps = l.kind == blast::PIPE_BOMB || l.kind == blast::CHARGE;
            let ahead = || (wrap_angle(atan2(-((l.at[0] - p[0]) as f32), -((l.at[1] - p[1]) as f32)) - n.look).abs() as f64) < n.skill.view;
            if fleeing || beeps || (ahead() && self.npc_line(world, eye, [l.at[0], l.at[1], l.at[2] + 4.0])) {
                best = Some((d, l.at));
            }
        }
        best.map(|b| b.1)
    }

    // NPCs do not stay by a thing that is about to go up, nor in or by a house that cracks or is on its way down. True while `n` is getting away
    // from one.
    pub(crate) fn npc_flees(&mut self, world: &World, n: &mut Npc) -> bool {
        let p = n.place();
        let fleeing = n.going.goal.map_or(false, |g| g.what == FLEES_IT);
        if let Some(at) = self.npc_minds_lit(world, n, fleeing) {
            // straight away from it
            let (dx, dy) = (p[0] - at[0], p[1] - at[1]);
            let d = dx.hypot(dy);
            let (ux, uy) = if d > 1.0 { (dx / d, dy / d) } else { (1.0, 0.0) };
            let (x, y) = (at[0] + ux * RUNS_FROM, at[1] + uy * RUNS_FROM);
            if !fleeing || n.going.goal.map_or(true, |g| (g.at[0] - x).abs().max((g.at[1] - y).abs()) > 100.0) {
                n.going.go_to(Spot { what: FLEES_IT, id: 0, at: [x, y, world.footing(x, y)], worth: 1.0, side: 0 });
                n.day.stop();
            }
            return true;
        }
        // (who has run stays off until it lies, and does not turn back at the first step past the line)
        let keeps = if fleeing { RUNS_TO + KEEPS_OFF } else { KEEPS_OFF };
        let near = |s: &HouseSpec| housechange::over(s, p[0], p[1], keeps) && p[2] < s.top() + town::far_rise(s) + 30.0;
        let mut house: Option<HouseSpec> = None;
        for c in world.ruins.cracks.iter() {
            if near(&c.spec) {
                house = Some(c.spec);
            }
        }
        for r in world.ruins.list.iter() {
            if !r.lies() && near(&r.spec) {
                house = Some(r.spec);
            }
        }
        // (and one that burns as one that cracks)
        for h in self.blaze.houses.iter() {
            if near(&h.spec) && self.blaze.alight_in((h.spec.lcx, h.spec.lcy)) > 0 {
                house = Some(h.spec);
            }
        }
        match house {
            Some(s) => {
                // from inside, by a door to the nearest side; once out, straight away from where one is by then
                let out = !housechange::over(&s, p[0], p[1], 0.0) && housechange::over(&s, p[0], p[1], RUNS_TO - 20.0);
                if !fleeing || out {
                    let (x, y) = housechange::beside(&s, p[0], p[1], RUNS_TO);
                    // (not anew at every step)
                    if !fleeing || n.going.goal.map_or(true, |g| (g.at[0] - x).abs().max((g.at[1] - y).abs()) > 100.0) {
                        n.going.go_to(Spot { what: FLEES_IT, id: 0, at: [x, y, world.footing(x, y)], worth: 1.0, side: 0 });
                        n.day.stop();
                    }
                }
                true
            }
            None => {
                if fleeing {
                    n.going.stop();
                }
                false
            }
        }
    }
}

// Legs and nothing else: towards the next point of its way, as fast as they will.
pub(crate) fn run_on(n: &Npc, c: &mut Controls) {
    let p = n.place();
    let (dx, dy) = ((p[0] - n.going.next[0]) as f32, (p[1] - n.going.next[1]) as f32);
    let turn = if dx * dx + dy * dy > 1.0 { wrap_angle(atan2(dx, dy) - n.look) } else { 0.0 };
    c.turn = turn.max(-TURN).min(TURN);
    c.ahead = if !n.going.there && turn.abs() < 1.0 && dx * dx + dy * dy > 1.0 { 1.0 } else { 0.0 };
    c.aside = 0.0;
    c.sprint = true;
    c.sneak = false;
    c.aim = false;
    c.fire = false;
    c.reload = false;
    c.act = false;
    c.goal = GO_ON;
}

impl World {
    // The houses that came down stand again: their removals are taken back, and one that a line of the edits had put there gets its line back. All of them,
    // or all but those by something built, which lie in their rubble as they were. What cracks far from anything built holds again.
    pub fn raise_ruins(&mut self, all: bool) {
        if !self.ruins.any() && self.ruins.cracks.is_empty() && self.ruins.went.is_empty() {
            return;
        }
        let kept: Vec<bool> = self.ruins.list.iter().map(|r| !all && self.is_kept(r.x, r.y)).collect();
        let cracks: Vec<bool> = self.ruins.cracks.iter().map(|c| {
            let (x, y) = town::house_centre(&c.spec);
            !all && self.is_kept(x, y)
        }).collect();
        let mut e = self.edits.clone();
        for (k, r) in self.ruins.list.iter_mut().enumerate() {
            if kept[k] {
                lie_down(r);
                continue;
            }
            if r.placed {
                if let Some(p) = r.was {
                    e.places.push(p);
                }
            } else {
                e.removals.retain(|m| !(m.kind == edits::HOUSE && m.line == 0 && m.x == r.x && m.y == r.y));
            }
        }
        // (and those whose rubble has made room for others: `true` in `gone` is one that stands again)
        let gone: Vec<bool> = self.ruins.went.iter().map(|w| all || !self.is_kept(w.0, w.1)).collect();
        for (k, &(x, y, was)) in self.ruins.went.iter().enumerate() {
            if !gone[k] {
                continue;
            }
            match was {
                Some(p) => e.places.push(p),
                None => e.removals.retain(|m| !(m.kind == edits::HOUSE && m.line == 0 && m.x == x && m.y == y)),
            }
        }
        for k in (0..cracks.len()).rev() {
            if !cracks[k] {
                self.ruins.cracks.remove(k);
            }
        }
        for k in (0..gone.len()).rev() {
            if gone[k] {
                self.ruins.went.remove(k);
            }
        }
        // (those whose houses stand again go: Ruins::agree)
        if kept.iter().any(|k| !k) || gone.iter().any(|g| *g) {
            self.change_edits(e);
        }
    }

    // The houses of these lots come down again, and lie at once: what was kept of an earlier session (keep.rs). A lot with no house is passed over.
    pub(crate) fn raze_again(&mut self, lots: &Vec<(f64, f64)>, near: (f64, f64)) {
        for &(lot_x, lot_y) in lots.iter() {
            if self.ruins.list.iter().any(|r| r.spec.lcx == lot_x && r.spec.lcy == lot_y) {
                continue;
            }
            let found = things::house_specs_near(self, lot_x, lot_y, 900.0).iter().find(|h| h.0.lcx == lot_x && h.0.lcy == lot_y).map(|h| h.0);
            if let Some(s) = found {
                if self.raze(&s, near) {
                    for r in self.ruins.list.iter_mut() {
                        if r.spec.lcx == lot_x && r.spec.lcy == lot_y {
                            lie_down(r);
                        }
                    }
                }
            }
        }
    }
}

// All down, and whom it hit has been hit.
fn lie_down(r: &mut Ruin) {
    r.age = r.age.max(collapse::TAKES);
    r.told = ruins::LANDED;
}

// The open house of this lot.
fn open_house(world: &World, lot_x: f64, lot_y: f64) -> Option<&HouseWalk> {
    for s in world.slots.iter() {
        if !s.live {
            continue;
        }
        for h in s.open.iter() {
            if h.spec.lcx == lot_x && h.spec.lcy == lot_y {
                return Some(h);
            }
        }
    }
    None
}

impl Survival {
    // Once a step, before anybody is moved for a house that is gone: who is under one that has just given way, and who is by one that now lies.
    // `before` is where the player was a step ago: by now the floor may have gone from under the figure.
    pub(crate) fn collapse_falls(&mut self, world: &mut World, ch: &Character, before: (f64, f64, f64)) {
        if !world.ruins.any() {
            self.collapse.falling.clear();
            return;
        }
        for k in 0..world.ruins.list.len() {
            let r = &world.ruins.list[k];
            let (told, lies) = (r.told, r.lies());
            let (s, x, y) = (r.spec, r.x, r.y);
            if told == ruins::FALLS {
                world.ruins.list[k].told = ruins::HEARD;
                self.house_falls(world, ch, before, k);
            } else if told == ruins::HEARD && lies {
                world.ruins.list[k].told = ruins::LANDED;
                let stacks = self.house_lands(world, ch, &s, x, y);
                self.lay_in_rubble(&world.ruins.list[k], stacks);
                self.logs_come_down(world, &world.ruins.list[k].spec.clone());
            }
        }
        // (one that `undo` has put back)
        let list = &world.ruins.list;
        self.collapse.falling.retain(|f| list.iter().any(|r| r.spec.lcx == f.lot.0 && r.spec.lcy == f.lot.1));
    }

    // It gives way: whoever is in it is hit, the zombies in it are under it for good, and what was in and on it goes under with it.
    fn house_falls(&mut self, world: &mut World, ch: &Character, before: (f64, f64, f64), k: usize) {
        let (s, x, y) = (world.ruins.list[k].spec, world.ruins.list[k].x, world.ruins.list[k].y);
        let s = &s;
        let amount = if ruins::stuff_of(s) == Some(breaking::SIDING) { s.base - s.top() } else { s.top() - s.base };
        self.event(EventKind::HouseFalls, x, y, s.base, amount);
        self.foes.noise(x, y, s.base, collapse::FALL_HEARD);
        let mut hit = Falling { lot: (s.lcx, s.lcy), player: false, npcs: Vec::new(), stacks: Vec::new() };

        let near = (before.0 - ch.x).abs() < 60.0 && (before.1 - ch.y).abs() < 60.0;
        let z = if near { before.2.max(ch.z) } else { ch.z };
        let how = under(s, ch.x, ch.y, z, 0.0);
        if how != CLEAR && !self.dead {
            self.hurt_player_by(Blow::House, if how == INSIDE { collapse::INSIDE } else { collapse::INSIDE * 0.5 }, [x, y, s.base], false);
            hit.player = true;
        }
        // what one hid in, climbed through or looked into is gone with it
        if under(s, ch.x, ch.y, z, 8.0) != CLEAR {
            self.moved_away();
            self.barring = None;
            self.slip = None;
            self.leap_at = None;
            self.leap_hold = None;
        }
        if self.loot.source.map_or(false, |t| housechange::over(s, t.x, t.y, 8.0)) {
            self.close_container();
        }

        let mut ids: Vec<(u32, u8)> = Vec::new();
        for n in self.npcs.list.iter_mut() {
            let p = n.place();
            if n.aloft() || !housechange::over(s, p[0], p[1], 0.0) {
                continue;
            }
            n.within = false; // (no house holds them now: they are not to wait for its rooms)
            let how = under(s, p[0], p[1], p[2], 0.0);
            if how != CLEAR && !n.dead {
                ids.push((n.id, how));
            }
        }
        for (id, how) in ids {
            self.npc_wounded(id, if how == INSIDE { collapse::INSIDE } else { collapse::INSIDE * 0.5 }, false, 0, [x, y, s.base]);
            hit.npcs.push(id);
        }

        let died = self.foes.bury(s);
        for z in died.iter() {
            self.collapse_kill(z);
        }
        hit.stacks = self.what_is_left(&world.ruins.list[k]);
        self.built_left(world, k, &mut hit.stacks);
        self.collapse.falling.push(hit);
    }

    // Of what lay in the house's furniture, as it would have been found now, and of what lay on its floors, a third: those stacks. The rest is gone.
    fn what_is_left(&mut self, r: &Ruin) -> Vec<(Stack, Vec<Entry>)> {
        let s = &r.spec;
        let mut all: Vec<(Stack, Vec<Entry>)> = Vec::new();
        let (hx, hy) = house_key(s);
        for h in self.loot.shelves.houses.iter_mut() {
            if h.hx == hx && h.hy == hy {
                for t in h.things.iter() {
                    all.push((t.stack, Vec::new()));
                }
                h.things.clear();
            }
        }
        let mut write = 0;
        for read in 0..self.loot.ground.len() {
            let g = &self.loot.ground[read];
            if housechange::over(s, g.x, g.y, 0.0) && g.z > s.base - 100.0 {
                all.push((g.stack, g.cargo.clone()));
            } else {
                self.loot.ground.swap(write, read);
                write += 1;
            }
        }
        self.loot.ground.truncate(write);

        let most = ((all.len() as f64 * collapse::LOOT_LEFT).ceil() as usize).min(MOST_STACKS);
        let mut chosen: Vec<(f64, usize)> = Vec::new();
        for n in 0..all.len() {
            let draw = r.draw(n as i32, 40);
            if draw < collapse::LOOT_LEFT {
                chosen.push((draw, n));
            }
        }
        chosen.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        chosen.iter().take(most).map(|c| (all[c.1].0, all[c.1].1.clone())).collect()
    }

    // What the player built in and on it is gone; half of what it was made of lies in the rubble, and all that was in a crate.
    fn built_left(&mut self, world: &mut World, k: usize, stacks: &mut Vec<(Stack, Vec<Entry>)>) {
        let s = world.ruins.list[k].spec;
        let mut made: Vec<(ItemId, u32)> = Vec::new();
        let add = |made: &mut Vec<(ItemId, u32)>, what: ItemId, count: u16| {
            if count > 0 {
                match made.iter().position(|m| m.0 == what) {
                    Some(i) => made[i].1 += count as u32,
                    None => made.push((what, count as u32)),
                }
            }
        };

        // cubes, as taking them back would give
        let mut i = 0;
        while i < world.blocks.list.len() {
            let b = world.blocks.list[i];
            if housechange::over(&s, b.x, b.y, building::SIDE * 0.5) {
                let _ = world.blocks.remove(i);
                self.foes.forget_ways();
                if b.framed() {
                    for m in Survival::frame_gives(world, &b) {
                        add(&mut made, m.0, m.1);
                    }
                    continue;
                }
                let d = building::def(b.kind);
                if b.left > building::WHOLE {
                    add(&mut made, d.item, d.cost);
                }
            } else {
                i += 1;
            }
        }
        // and what was only planned there
        while let Some(i) = world.blocks.plans.iter().position(|p| housechange::over(&s, p.b.x, p.b.y, building::SIDE * 0.5)) {
            for m in world.blocks.plans.remove(i).brought() {
                add(&mut made, m.0, m.1);
            }
        }
        // boards, patches and bars
        for b in world.ruins.list[k].back.iter() {
            add(&mut made, b.0, b.1);
        }
        // what was crafted and stands there, and what is only planned
        let mut i = 0;
        while i < self.craft.props.len() {
            let p = &self.craft.props[i];
            let (kind, there) = (p.kind, housechange::over(&s, p.x, p.y, 0.0));
            if !there {
                i += 1;
                continue;
            }
            for id in 0..craft::count(true) {
                let r = craft::def(id as u8);
                if let Output::Prop(made_kind) = r.out {
                    if made_kind == kind {
                        for n in 0..r.part_count {
                            add(&mut made, r.parts[n].item, r.parts[n].count);
                        }
                    }
                }
            }
            let p = self.craft.props.remove(i);
            self.camp_spill(&p); // (on the floor, and with the rest of what lies there on the rubble when it is down)
        }
        let mut i = 0;
        while i < self.craft.blueprints.len() {
            let b = &self.craft.blueprints[i];
            if !housechange::over(&s, b.x, b.y, 0.0) {
                i += 1;
                continue;
            }
            let r = craft::def(b.recipe);
            for n in 0..r.part_count {
                add(&mut made, r.parts[n].item, b.filled[n]);
            }
            let id = b.id;
            self.craft.blueprints.remove(i);
            if self.craft.active == Some(id) {
                self.craft.active = None;
            }
            if self.craft.assembling == Some(id) {
                self.craft.assembling = None;
                self.craft.by_key = false;
            }
        }

        let mut list: Vec<Stack> = Vec::new();
        for (what, count) in made {
            let half = (count as f64 * collapse::BUILT_LEFT) as u32;
            if half > 0 {
                loot::put_in(&mut list, Stack { item: what, count: half.min(u16::MAX as u32) as u16 });
            }
        }
        for stack in list {
            stacks.push((stack, Vec::new()));
        }
    }

    // It lies in its rubble now: each stack at a place of its own, on top. What came to lie there while it fell is lifted onto it.
    fn lay_in_rubble(&mut self, r: &Ruin, stacks: Vec<(Stack, Vec<Entry>)>) {
        let s = &r.spec;
        for g in self.loot.ground.iter_mut() {
            if let Some(top) = r.top(g.x, g.y, 1.0).filter(|_t| housechange::over(s, g.x, g.y, 0.0)) {
                g.z = g.z.max(top);
            }
        }
        let inset = OUT_OF_STUBS;
        for n in 0..stacks.len() {
            let u = (r.draw(n as i32, 41) - 0.5) * (s.w - 2.0 * inset).max(0.0);
            let v = (r.draw(n as i32, 42) - 0.5) * (s.d - 2.0 * inset).max(0.0);
            let (x, y) = to_world(s, s.shift + u, s.front_b - s.d * 0.5 + v);
            let z = r.top(x, y, 1.0).unwrap_or(s.base);
            let _ = self.loot.lay(x, y, z, stacks[n].0, stacks[n].1.clone());
        }
    }

    // It lies: whoever stood by it is struck by what flew, once. Returns what is to lie in the rubble.
    fn house_lands(&mut self, world: &World, ch: &Character, s: &HouseSpec, x: f64, y: f64) -> Vec<(Stack, Vec<Entry>)> {
        let lot = (s.lcx, s.lcy);
        let mut hit = Falling { lot: lot, player: false, npcs: Vec::new(), stacks: Vec::new() };
        if let Some(k) = self.collapse.falling.iter().position(|f| f.lot == lot) {
            hit = self.collapse.falling.remove(k);
        }
        let top = s.top();
        let by = |px: f64, py: f64, pz: f64| housechange::over(s, px, py, collapse::NEAR) && pz < top && pz > s.base - 100.0;
        // (in a vehicle nothing comes to one)
        let inside = !self.player.on_foot && self.ride.is_none();
        if !hit.player && !inside && !self.dead && by(ch.x, ch.y, ch.z) {
            self.hurt_player_by(Blow::House, collapse::BESIDE, [x, y, s.base], false);
        }
        let mut ids: Vec<u32> = Vec::new();
        for n in self.npcs.list.iter() {
            let p = n.place();
            if !n.aloft() && !n.dead && by(p[0], p[1], p[2]) && !hit.npcs.contains(&n.id) {
                ids.push(n.id);
            }
        }
        for id in ids {
            self.npc_wounded(id, collapse::BESIDE, false, 0, [x, y, s.base]);
        }
        let harm = foe::def(foe::WALKER).hp * 0.1;
        for i in 0..self.foes.list.len() {
            let was = self.foes.list[i];
            if !was.alive() || !by(was.x, was.y, was.z) {
                continue;
            }
            // (no blow of the player's: whoever lives through it has not learnt where that one is)
            if self.hurt_zombie_by(world, i, harm, false, x, y, timber::REELS, 0.0, u32::MAX) {
                let z = self.foes.list[i];
                self.collapse_kill(&z);
            } else {
                let z = &mut self.foes.list[i];
                z.mind = was.mind;
                z.hunt = was.hunt;
                z.after = was.after;
                z.rest = was.rest;
                z.face_x = was.face_x;
                z.face_y = was.face_y;
            }
        }
        // the dead under it are not seen again
        self.npcs.list.retain(|n| {
            let p = n.place();
            !(n.dead && !n.aloft() && under(s, p[0], p[1], p[2], 0.0) != CLEAR)
        });
        hit.stacks
    }

    // One that a falling house has killed counts as the player's.
    fn collapse_kill(&mut self, z: &Zombie) {
        self.kills += 1;
        if self.mode.rewards {
            self.needs.stamina = (self.needs.stamina + survival::needs::KILL_STAMINA).min(survival::needs::MAX);
        }
        self.event(EventKind::ZombieDied, z.x, z.y, z.z, z.kind as f64);
    }

    // Once a step, when all blows have landed: each house that lost a piece, or has another load, is asked once how it stands. (One that cracks
    // cannot be saved.)
    pub fn collapse_ask(&mut self, world: &mut World) {
        self.collapse.first = None;
        if self.collapse.asked.is_empty() {
            return;
        }
        let asked = std::mem::replace(&mut self.collapse.asked, Vec::new());
        for (lx, ly) in asked {
            if world.ruins.cracks.iter().any(|c| c.spec.lcx == lx && c.spec.lcy == ly) {
                continue;
            }
            let (spec, held, load) = match open_house(world, lx, ly) {
                Some(h) => (h.spec, h.held(&world.doors), survive_timber::load_on(world, h)),
                None => continue,
            };
            let stuff = match ruins::stuff_of(&spec) {
                Some(k) => k,
                None => continue,
            };
            let how = collapse::state(&held, load);
            if how == collapse::FIRM {
                // (whose tree is chopped away stops, and is heard anew if it groans again)
                self.collapse.groaned.retain(|g| g.0 != lx || g.1 != ly);
                continue;
            }
            let (x, y) = town::house_centre(&spec);
            let z = spec.base;
            let high = spec.top() - spec.base;
            let amount = if stuff == breaking::SIDING { -high } else { high };
            // (in a world that takes no more changes it goes on standing, and groans)
            if how == collapse::GIVES_WAY && world.crack(&spec, collapse::CRACKS) {
                self.event(EventKind::HouseCracks, x, y, z, amount);
                self.foes.noise(x, y, z, collapse::GROAN_HEARD);
                continue;
            }
            match self.collapse.groaned.iter().position(|g| g.0 == lx && g.1 == ly) {
                Some(i) => {
                    if self.seconds - self.collapse.groaned[i].2 < collapse::GROAN_AGAIN {
                        continue;
                    }
                    self.collapse.groaned[i].2 = self.seconds;
                }
                None => {
                    self.collapse.groaned.push((lx, ly, self.seconds));
                    self.collapse.first = Some((x, y));
                    self.collapse.tree_on_it = load > 0.0;
                }
            }
            self.event(EventKind::HouseGroans, x, y, z, amount);
            self.foes.noise(x, y, z, collapse::GROAN_HEARD);
        }
    }
}
