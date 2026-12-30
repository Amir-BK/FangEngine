// survive_craft - diegetic C1 world-blueprint crafting (Ground, Table, Workbench):
// place a translucent 3D blueprint on a flat ground patch, house table/counter/desk, or barn/hangar/player workbench;
// feed components from the bag or loose world items directly onto the blueprint (each part snaps solid immediately);
// hold E (or click Assemble) to assemble with periodic zombie-alerting noise pulses.
// Interrupting pauses safely with deposited parts intact; refunding returns 100% of deposited parts (overflow spills to ground).
// Pure rules live in survival::craft. Drawing ghosts and the drop-zone overlay live in worldvk/src/craftdraw.rs.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_LIT, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin};
use survival::bag::{self, Cell, Entry, Stack, HANDS, INSIDE, PLACES};
use survival::camp;
use survival::craft::{self, Output, MAX_PARTS, PROP_BARREL, PROP_CAMPFIRE, PROP_CRATE, PROP_SNARE, PROP_SPIKES, PROP_WORKBENCH, PROP_WORK_LIGHT, SURFACE_BENCH, SURFACE_GROUND, SURFACE_TABLE};
use survival::item::{self, ItemId};
use worldgen::civic;
use worldgen::furnish::{COFFEE_TABLE, COUNTER, DESK, REMOVED, TABLE};

use crate::digest::Mix;
use crate::housewalk::{self, to_world};
use crate::shapes::{prism, pt, quad_pts};
use crate::sites;
use crate::survive::{EventKind, Step, Survival};
use crate::survive_loot::{self, slab};
use crate::world::World;

const GROUND_AHEAD: f64 = 66.0;
const BENCH_REACH: f64 = 95.0;
const TABLE_REACH: f64 = 85.0;
const WORKBENCH_TOP: f64 = 26.0;
const FIRE_TOUCH: f64 = 26.0;
const SPIKE_TOUCH: f64 = 30.0;
const SPIKE_WEAR: f64 = 0.4;
const NOTICE_SECONDS: f64 = 3.0;
const CHALK: Color = Color { r: 215, g: 240, b: 255 };
const READY_GHOST: Color = Color { r: 255, g: 215, b: 110 };
const CYAN_GHOST: Color = Color { r: 120, g: 215, b: 255 };

#[derive(Clone, Copy)]
pub struct Blueprint {
    pub id: u32,
    pub recipe: u8,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub filled: [u16; MAX_PARTS],
    pub progress: f64,
    pub noise_step: u32,
}

#[derive(Clone, Copy)]
pub struct CraftProp {
    pub id: u32,
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub age: f64,
    pub hp: f64,
    pub on: bool,
}

pub struct Craft {
    pub blueprints: Vec<Blueprint>,
    pub props: Vec<CraftProp>,
    pub active: Option<u32>,
    pub assembling: Option<u32>,
    pub target: Option<u32>,
    pub target_prop: Option<u32>,
    pub unlocked: u32, // all recipes unlocked by default (u32::MAX); clean hook for future discovery
    pub surface: u8,
    pub notice: &'static str,
    pub notice_left: f64,
    pub pending_place: Option<u8>,
    pub by_key: bool, // true when assembling started from holding E in-world
    pub cook: Option<(u32, f64)>, // (campfire prop id, elapsed seconds)
    next_id: u32,
}

impl Craft {
    pub fn new() -> Craft {
        Craft {
            blueprints: Vec::new(),
            props: Vec::new(),
            active: None,
            assembling: None,
            target: None,
            target_prop: None,
            unlocked: u32::MAX,
            surface: SURFACE_GROUND,
            notice: "",
            notice_left: 0.0,
            pending_place: None,
            by_key: false,
            cook: None,
            next_id: 1,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.blueprints.is_empty() && self.props.is_empty()
    }

    pub fn mix(&self, m: &mut Mix) {
        for bp in self.blueprints.iter() {
            m.word(bp.id as u64);
            m.word(bp.recipe as u64);
            m.long(bp.x);
            m.long(bp.y);
            m.long(bp.z);
            m.real(bp.yaw);
            for k in 0..MAX_PARTS {
                m.word(bp.filled[k] as u64);
            }
            m.long(bp.progress);
        }
        for p in self.props.iter() {
            m.word(p.id as u64);
            m.word(p.kind as u64);
            m.long(p.x);
            m.long(p.y);
            m.long(p.z);
            m.real(p.yaw);
            m.long(p.age);
            m.long(p.hp);
            m.flag(p.on);
        }
    }

    // Something that was made, or begun, before this life: it gets a number of this one (keep.rs, Game::new_life).
    // Answers the number; 0: there are too many.
    pub fn put_prop(&mut self, p: CraftProp) -> u32 {
        if self.props.len() >= craft::MAX_PROPS {
            return 0;
        }
        let mut p = p;
        p.id = self.next_id;
        self.next_id += 1;
        self.props.push(p);
        p.id
    }

    pub fn put_blueprint(&mut self, b: Blueprint) {
        if self.blueprints.len() < craft::MAX_BLUEPRINTS {
            let mut b = b;
            b.id = self.next_id;
            b.noise_step = (b.progress / craft::NOISE_TICK).floor() as u32;
            self.next_id += 1;
            self.blueprints.push(b);
        }
    }

    pub fn bp_index(&self, id: u32) -> Option<usize> {
        self.blueprints.iter().position(|b| b.id == id)
    }

    pub fn bp(&self, id: u32) -> Option<&Blueprint> {
        self.blueprints.iter().find(|b| b.id == id)
    }

    pub fn prop(&self, id: u32) -> Option<&CraftProp> {
        self.props.iter().find(|p| p.id == id)
    }

    pub fn say(&mut self, msg: &'static str) {
        self.notice = msg;
        self.notice_left = NOTICE_SECONDS;
    }

    pub fn part_world(bp: &Blueprint, off: [f64; 3]) -> [f64; 3] {
        let fx = -(sin(bp.yaw) as f64);
        let fy = -(cos(bp.yaw) as f64);
        let rx = cos(bp.yaw) as f64;
        let ry = -(sin(bp.yaw) as f64);
        [bp.x + rx * off[0] + fx * off[1], bp.y + ry * off[0] + fy * off[1], bp.z + off[2]]
    }
}

fn place_filled(list: &[Entry], place: u8) -> bool {
    if place >= PLACES {
        return false;
    }
    list.iter().any(|e| e.place == place + INSIDE)
}

fn flat_dist(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = bx - ax;
    let dy = by - ay;
    (dx * dx + dy * dy).sqrt()
}

fn recolor_from(b: &mut Batch, from: usize, col: Color) {
    let n = b.colors.len();
    for i in from..n {
        b.colors[i] = col;
    }
}

impl Survival {
    // Detects the best crafting surface near the player and where a blueprint would snap.
    pub fn craft_spot(&self, world: &World) -> (u8, [f64; 3], f32) {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let yaw = self.gaze;

        // 1. Player-built Field workbench within BENCH_REACH
        let mut best_bench: Option<(f64, [f64; 3], f32)> = None;
        for p in self.craft.props.iter() {
            if p.kind != PROP_WORKBENCH || (p.z - pz).abs() > 45.0 {
                continue;
            }
            let d = flat_dist(px, py, p.x, p.y);
            if d <= BENCH_REACH {
                if best_bench.map_or(true, |b| d < b.0) {
                    best_bench = Some((d, [p.x, p.y, p.z + WORKBENCH_TOP], p.yaw));
                }
            }
        }
        if let Some((_, at, byaw)) = best_bench {
            return (SURFACE_BENCH, at, byaw);
        }

        // 2. Nearby open house furniture (TABLE, COUNTER, DESK, COFFEE_TABLE).
        //    Barn/hangar tables and counters count as a full Workbench.
        let mut best_furn: Option<(f64, u8, [f64; 3], f32)> = None;
        let pcx = (px / 1000.0).floor() as i32;
        let pcy = (py / 1000.0).floor() as i32;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let slot = match world.get(pcx + dx, pcy + dy) {
                    Some(i) => i,
                    None => continue,
                };
                for h in world.slots[slot].open.iter() {
                    if flat_dist(px, py, h.spec.lcx, h.spec.lcy) > 1000.0 {
                        continue;
                    }
                    let pi = match housewalk::find_plan(&world.plans, &h.spec) {
                        Some(idx) if world.plans[idx].ready() => idx,
                        _ => continue,
                    };
                    let ps = &world.plans[pi];
                    let is_workshop = h.spec.civic == civic::BARN || h.spec.civic == sites::HANGAR;
                    for piece in ps.pieces.iter() {
                        if piece.state == REMOVED || piece.floor >= h.storeys {
                            continue;
                        }
                        if piece.kind != TABLE && piece.kind != COUNTER && piece.kind != DESK && piece.kind != COFFEE_TABLE {
                            continue;
                        }
                        let fz = h.floor_z(piece.floor);
                        if (fz - pz).abs() > 40.0 {
                            continue;
                        }
                        let (wx, wy) = to_world(&h.spec, h.a0 + piece.x, h.f0 + piece.y);
                        let d = flat_dist(px, py, wx, wy);
                        if d > TABLE_REACH {
                            continue;
                        }
                        let tier = if is_workshop && (piece.kind == COUNTER || piece.kind == TABLE) {
                            SURFACE_BENCH
                        } else {
                            SURFACE_TABLE
                        };
                        let better = match best_furn {
                            None => true,
                            Some((bd, bt, _, _)) => tier > bt || (tier == bt && d < bd),
                        };
                        if better {
                            let top = fz + piece.base + piece.height + 0.15;
                            best_furn = Some((d, tier, [wx, wy, top], yaw));
                        }
                    }
                }
            }
        }
        if let Some((_, tier, at, fyaw)) = best_furn {
            return (tier, at, fyaw);
        }

        // 3. Fallback: flat ground patch ahead of the player
        let gx = px - (sin(yaw) as f64) * GROUND_AHEAD;
        let gy = py - (cos(yaw) as f64) * GROUND_AHEAD;
        let gz = world.stand(gx, gy, pz);
        (SURFACE_GROUND, [gx, gy, gz], yaw)
    }

    // How many recipes there are here, and which is the i-th of them: those of the guns' parts and of the pipe bomb are not in every mode.
    pub fn recipes(&self) -> usize {
        craft::count_with(self.arms, self.mode.pipe_bombs)
    }

    pub fn recipe(&self, i: usize) -> u8 {
        craft::nth_with(i, self.arms, self.mode.pipe_bombs)
    }

    pub fn craft_unlocked(&self, recipe_id: u8) -> bool {
        if (recipe_id as usize) >= craft::ALL {
            return false;
        }
        (self.craft.unlocked & (1u32 << recipe_id)) != 0
    }

    // Places a zero-cost translucent blueprint on the best nearby surface.
    pub fn craft_place(&mut self, world: &World, recipe_id: u8) -> Result<u32, &'static str> {
        if !craft::is_there_with(recipe_id, self.arms, self.mode.pipe_bombs) {
            return Err("unknown recipe");
        }
        if !self.craft_unlocked(recipe_id) {
            self.craft.say("Recipe not known");
            return Err("Recipe not known");
        }
        let r = craft::def(recipe_id);
        let (have, mut at, mut yaw) = self.craft_spot(world);
        self.craft.surface = have;
        if !craft::surface_ok(have, r.surface) {
            let msg = if r.surface == SURFACE_BENCH { "Needs a workbench" } else { "Needs a table or bench" };
            self.craft.say(msg);
            return Err(msg);
        }
        // what is to stand somewhere by itself stands on the ground, not on the bench beside it, and where there is room
        if let (Output::Prop(kind), SURFACE_GROUND) = (r.out, r.surface) {
            at = match self.camp_spot(world, kind, r.outdoor_only) {
                Ok(p) => p,
                Err(msg) => {
                    self.craft.say(msg);
                    return Err(msg);
                }
            };
            yaw = self.gaze; // (across the way that is looked, also with a bench near by)
        }
        if self.craft.blueprints.len() >= craft::MAX_BLUEPRINTS {
            self.craft.say(craft::PLANS_FULL);
            return Err(craft::PLANS_FULL);
        }
        let id = self.craft.next_id;
        self.craft.next_id += 1;
        self.craft.blueprints.push(Blueprint {
            id: id,
            recipe: recipe_id,
            x: at[0],
            y: at[1],
            z: at[2],
            yaw: yaw,
            filled: [0; MAX_PARTS],
            progress: 0.0,
            noise_step: 0,
        });
        self.craft.active = Some(id);
        self.craft.assembling = None;
        self.craft.by_key = false;
        self.event(EventKind::CraftPlaced, at[0], at[1], at[2], recipe_id as f64);
        Ok(id)
    }

    // Moves matching items out of one specific bag/lying cell into the blueprint.
    pub fn craft_feed_cell(&mut self, bp_id: u32, cell: Cell) -> bool {
        let bi = match self.craft.bp_index(bp_id) {
            Some(i) => i,
            None => return false,
        };
        let bp = self.craft.blueprints[bi];
        let r = craft::def(bp.recipe);
        let k = bag::lies(cell.place);
        if k.is_none() {
            if cell.place < PLACES && place_filled(&self.bag.list, cell.place) {
                self.craft.say("Empty garment first");
                return false;
            }
            let e = match self.bag.get(cell) {
                Some(x) => x,
                None => return false,
            };
            let pi = match craft::can_feed_item(&bp.filled, &r, e.item) {
                Some(idx) => idx,
                None => {
                    self.craft.say("Not needed for this blueprint");
                    return false;
                }
            };
            let need = craft::part_need(&bp.filled, &r, pi);
            let want = need.min(e.count);
            if want == 0 {
                return false;
            }
            let before = self.bag.hand().map(|x| x.item);
            let took = self.bag.take(cell, want);
            if took == 0 {
                return false;
            }
            self.hand_changed(before);
            self.craft.blueprints[bi].filled[pi] += took;
            let part_pos = Craft::part_world(&bp, r.parts[pi].off);
            self.event(EventKind::CraftPart, part_pos[0], part_pos[1], part_pos[2], e.item as f64);
            return true;
        }
        let k = k.unwrap_or(0);
        let mut list = match self.lying_list(k) {
            Some(l) => l,
            None => return false,
        };
        let idx = match bag::index_in(&list, crate::survive_bag::there(cell)) {
            Some(i) => i,
            None => return false,
        };
        let e = list[idx];
        let pi = match craft::can_feed_item(&bp.filled, &r, e.item) {
            Some(i) => i,
            None => {
                self.craft.say("Not needed for this blueprint");
                return false;
            }
        };
        let need = craft::part_need(&bp.filled, &r, pi);
        let want = need.min(e.count);
        if want == 0 {
            return false;
        }
        let took = bag::take(&mut list, idx, want);
        if took == 0 {
            return false;
        }
        self.set_lying(k, &list);
        self.craft.blueprints[bi].filled[pi] += took;
        let part_pos = Craft::part_world(&bp, r.parts[pi].off);
        self.event(EventKind::CraftPart, part_pos[0], part_pos[1], part_pos[2], e.item as f64);
        true
    }

    // Feeds one needed ingredient from the bag (checking the hand slot first).
    pub fn craft_feed_bag(&mut self, bp_id: u32) -> bool {
        let (filled, r) = match self.craft.bp(bp_id) {
            Some(b) => (b.filled, craft::def(b.recipe)),
            None => return false,
        };
        if let Some(e) = self.bag.hand() {
            if !place_filled(&self.bag.list, HANDS) && craft::can_feed_item(&filled, &r, e.item).is_some() {
                return self.craft_feed_cell(bp_id, Cell::on(HANDS));
            }
        }
        let mut chosen: Option<Cell> = None;
        for e in self.bag.list.iter() {
            if e.place < PLACES && place_filled(&self.bag.list, e.place) {
                continue;
            }
            if craft::can_feed_item(&filled, &r, e.item).is_some() {
                chosen = Some(Cell::of(e));
                break;
            }
        }
        match chosen {
            Some(c) => self.craft_feed_cell(bp_id, c),
            None => false,
        }
    }

    // Pulls one matching loose ground item stack within LOOSE_PULL directly into the blueprint.
    pub fn craft_feed_loose(&mut self, bp_id: u32) -> bool {
        let bi = match self.craft.bp_index(bp_id) {
            Some(i) => i,
            None => return false,
        };
        let bp = self.craft.blueprints[bi];
        let r = craft::def(bp.recipe);
        for g_idx in 0..self.loot.ground.len() {
            let (gx, gy, gz, g_item, g_count, has_cargo) = {
                let g = &self.loot.ground[g_idx];
                (g.x, g.y, g.z, g.stack.item, g.stack.count, !g.cargo.is_empty())
            };
            if has_cargo || flat_dist(bp.x, bp.y, gx, gy) > craft::LOOSE_PULL || (bp.z - gz).abs() > 45.0 {
                continue;
            }
            if let Some(pi) = craft::can_feed_item(&bp.filled, &r, g_item) {
                let need = craft::part_need(&bp.filled, &r, pi);
                let take = need.min(g_count);
                if take == 0 {
                    continue;
                }
                if take == g_count {
                    self.loot.ground.remove(g_idx);
                } else {
                    self.loot.ground[g_idx].stack.count -= take;
                }
                self.craft.blueprints[bi].filled[pi] += take;
                let part_pos = Craft::part_world(&bp, r.parts[pi].off);
                self.event(EventKind::CraftPart, part_pos[0], part_pos[1], part_pos[2], g_item as f64);
                return true;
            }
        }
        false
    }

    // Pulls all matching loose ground items within LOOSE_PULL into the blueprint.
    pub fn craft_pull_all_loose(&mut self, bp_id: u32) -> u32 {
        let mut moved = 0u32;
        while self.craft_feed_loose(bp_id) {
            moved += 1;
        }
        moved
    }

    // Removes a blueprint and returns 100% of deposited items (overflow spills to ground).
    pub fn craft_refund(&mut self, bp_id: u32) -> bool {
        let bi = match self.craft.bp_index(bp_id) {
            Some(i) => i,
            None => return false,
        };
        let bp = self.craft.blueprints.remove(bi);
        let r = craft::def(bp.recipe);
        for k in 0..r.part_count {
            let qty = bp.filled[k];
            if qty == 0 {
                continue;
            }
            let id = r.parts[k].item;
            let got = self.bag.add(id, qty);
            if got < qty {
                self.drop_stack(Stack { item: id, count: qty - got }, bp.x, bp.y, bp.z);
            }
        }
        if self.craft.active == Some(bp_id) {
            self.craft.active = None;
        }
        if self.craft.assembling == Some(bp_id) {
            self.craft.assembling = None;
            self.craft.by_key = false;
        }
        self.event(EventKind::CraftRefund, bp.x, bp.y, bp.z, bp.recipe as f64);
        true
    }

    // Starts assembling a filled blueprint (progress pauses safely if interrupted).
    pub fn craft_start_assemble(&mut self, bp_id: u32, by_key: bool) -> bool {
        let bp = match self.craft.bp(bp_id) {
            Some(b) => *b,
            None => return false,
        };
        let r = craft::def(bp.recipe);
        if !craft::all_filled(&bp.filled, &r) {
            self.craft.say("Still missing components");
            return false;
        }
        if flat_dist(self.player.x, self.player.y, bp.x, bp.y) > craft::REACH {
            self.craft.say("Move closer to assemble");
            return false;
        }
        self.craft.assembling = Some(bp_id);
        self.craft.by_key = by_key;
        true
    }

    fn craft_finish_now(&mut self, bp_id: u32) {
        let bi = match self.craft.bp_index(bp_id) {
            Some(i) => i,
            None => return,
        };
        let r = craft::def(self.craft.blueprints[bi].recipe);
        if self.craft.props.len() >= craft::MAX_PROPS {
            if let Output::Prop(_) = r.out {
                self.craft.say(craft::PROPS_FULL);
                self.fort_say(craft::PROPS_FULL); // (the other is seen beside the open bag only)
                return;
            }
        }
        let bp = self.craft.blueprints.remove(bi);
        if self.craft.active == Some(bp_id) {
            self.craft.active = None;
        }
        if self.craft.assembling == Some(bp_id) {
            self.craft.assembling = None;
            self.craft.by_key = false;
        }
        match r.out {
            Output::Item(id, qty) => {
                let got = self.bag.add(id, qty);
                if got < qty {
                    self.drop_stack(Stack { item: id, count: qty - got }, bp.x, bp.y, bp.z);
                }
            }
            Output::Prop(kind) => {
                let pid = self.craft.next_id;
                self.craft.next_id += 1;
                let hp = camp::bears(kind);
                self.craft.props.push(CraftProp {
                    id: pid,
                    kind: kind,
                    x: bp.x,
                    y: bp.y,
                    z: bp.z,
                    yaw: bp.yaw,
                    age: 0.0,
                    hp: hp,
                    on: kind == PROP_CAMPFIRE || kind == PROP_WORK_LIGHT,
                });
            }
        }
        // the water is used up, and not the bottle
        for k in 0..r.part_count {
            if let Some(rest) = item::leaves(r.parts[k].item) {
                let got = self.bag.add(rest, r.parts[k].count);
                if got < r.parts[k].count {
                    self.drop_stack(Stack { item: rest, count: r.parts[k].count - got }, bp.x, bp.y, bp.z);
                }
            }
        }
        self.craft.say(r.name);
        self.event(EventKind::CraftDone, bp.x, bp.y, bp.z, bp.recipe as f64);
    }

    // Whether the player can afford `recipe_id` using bag + loose ground items near the current spot.
    pub fn craft_can_afford(&self, world: &World, recipe_id: u8) -> bool {
        let r = craft::def(recipe_id);
        let (_, at, _) = self.craft_spot(world);
        for k in 0..r.part_count {
            let need = r.parts[k].count as u32;
            let mut have = self.bag.count(r.parts[k].item);
            for g in self.loot.ground.iter() {
                if g.cargo.is_empty() && g.stack.item == r.parts[k].item && flat_dist(at[0], at[1], g.x, g.y) <= craft::LOOSE_PULL && (at[2] - g.z).abs() <= 45.0 {
                    have += g.stack.count as u32;
                }
            }
            if have < need {
                return false;
            }
        }
        true
    }

    pub fn craft_progress(&self) -> Option<f64> {
        let id = self.craft.assembling?;
        let bp = self.craft.bp(id)?;
        let r = craft::def(bp.recipe);
        if r.seconds <= 0.0 {
            return Some(1.0);
        }
        Some((bp.progress / r.seconds).min(1.0).max(0.0))
    }

    // Screen-friendly list of part world coordinates for an active blueprint: (idx, item, filled, need, world_pos).
    pub fn craft_part_world_points(&self, bp_id: u32) -> Vec<(usize, ItemId, u16, u16, [f64; 3])> {
        let mut out = Vec::new();
        let bp = match self.craft.bp(bp_id) {
            Some(b) => *b,
            None => return out,
        };
        let r = craft::def(bp.recipe);
        for i in 0..r.part_count {
            let p = r.parts[i];
            out.push((i, p.item, bp.filled[i], p.count, Craft::part_world(&bp, p.off)));
        }
        out
    }

    // Runs once a step from Survival::step.
    pub fn craft_step(&mut self, s: &Step, world: &World) {
        if self.craft.notice_left > 0.0 {
            self.craft.notice_left = (self.craft.notice_left - s.dt).max(0.0);
        }
        if let Some(rid) = self.craft.pending_place.take() {
            let _ = self.craft_place(world, rid);
        }
        let (have, _, _) = self.craft_spot(world);
        self.craft.surface = have;

        if self.dead || !self.player.on_foot {
            self.craft.assembling = None;
            self.craft.by_key = false;
            self.craft.target = None;
            self.craft.target_prop = None;
            return;
        }

        // Clear active focus if blueprint vanished or player walked well out of reach.
        if let Some(aid) = self.craft.active {
            let keep = match self.craft.bp(aid) {
                Some(bp) => flat_dist(self.player.x, self.player.y, bp.x, bp.y) <= craft::REACH * 1.8,
                None => false,
            };
            if !keep {
                self.craft.active = None;
                if self.craft.assembling == Some(aid) {
                    self.craft.assembling = None;
                    self.craft.by_key = false;
                }
            }
        }

        // Find nearest blueprint and interactive prop in front of the player.
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let fx = -(sin(self.gaze) as f64);
        let fy = -(cos(self.gaze) as f64);
        let mut best_bp: Option<(f64, u32)> = None;
        for bp in self.craft.blueprints.iter() {
            let d = flat_dist(px, py, bp.x, bp.y);
            if d > craft::REACH || (bp.z - pz).abs() > 55.0 {
                continue;
            }
            let dot = if d > 1.0 { ((bp.x - px) * fx + (bp.y - py) * fy) / d } else { 1.0 };
            if dot < 0.25 && d > 36.0 {
                continue;
            }
            let score = d - dot * 25.0;
            if best_bp.map_or(true, |b| score < b.0) {
                best_bp = Some((score, bp.id));
            }
        }
        self.craft.target = best_bp.map(|b| b.1);

        self.craft.target_prop = if self.camp.aside { None } else { self.camp_near(world, true) };

        // Advance active assembly (pauses cleanly when released, struck, or moved out of reach).
        let struck = self.events.iter().any(|e| e.kind == EventKind::Hurt && (e.x != px || e.y != py));
        if let Some(aid) = self.craft.assembling {
            let bi = match self.craft.bp_index(aid) {
                Some(i) => i,
                None => {
                    self.craft.assembling = None;
                    self.craft.by_key = false;
                    return;
                }
            };
            let bp = self.craft.blueprints[bi];
            let r = craft::def(bp.recipe);
            let out_of_reach = flat_dist(px, py, bp.x, bp.y) > craft::REACH + 15.0;
            let released = self.craft.by_key && !self.bag_open && !s.keys.interact_held;
            if struck || out_of_reach || released || !craft::all_filled(&bp.filled, &r) {
                self.craft.assembling = None;
                self.craft.by_key = false;
            } else {
                let next_p = bp.progress + s.dt;
                let step_no = (next_p / craft::NOISE_TICK).floor() as u32;
                let emit_noise = step_no > bp.noise_step;
                self.craft.blueprints[bi].progress = next_p;
                if emit_noise {
                    self.craft.blueprints[bi].noise_step = step_no;
                    self.foes.noise(bp.x, bp.y, bp.z, r.noise);
                    self.event(EventKind::CraftTick, bp.x, bp.y, bp.z, bp.recipe as f64);
                }
                if next_p >= r.seconds - 1.0e-9 && self.camp_crowded(&bp) {
                    self.craft.assembling = None;
                    self.craft.by_key = false;
                    self.fort_say("Somebody is in the way");
                } else if next_p >= r.seconds - 1.0e-9 {
                    self.craft_finish_now(aid);
                }
            }
        }

        // Advance campfire cooking if E is held beside a lit campfire with raw meat.
        if let Some((pid, done)) = self.craft.cook {
            let fire = self.craft.props.iter().find(|p| p.id == pid && p.kind == PROP_CAMPFIRE && p.on).copied();
            let valid = fire.map_or(false, |f| {
                !struck
                    && !self.dead
                    && !self.ui_open()
                    && s.keys.interact_held
                    && self.bag.count(item::RAW_MEAT) > 0
                    && flat_dist(px, py, f.x, f.y) <= craft::REACH + 15.0
                    && (f.z - pz).abs() <= 55.0
            });
            if !valid {
                self.craft.cook = None;
            } else if let Some(f) = fire {
                let next = done + s.dt;
                if next >= survival::fauna::cook_seconds() - 1.0e-9 {
                    if self.bag.spend(item::RAW_MEAT, 1) == 1 {
                        let left = self.bag.add(item::COOKED_MEAT, 1);
                        if left > 0 {
                            let _ = self.loot.lay(f.x, f.y, f.z, Stack { item: item::COOKED_MEAT, count: left }, Vec::new());
                        }
                        self.foes.noise(f.x, f.y, f.z, 900.0);
                        self.event(EventKind::MeatCooked, f.x, f.y, f.z, 1.0);
                        self.craft.say("Cooked meat");
                    }
                    self.craft.cook = None;
                } else {
                    self.craft.cook = Some((pid, next));
                }
            }
        }

        // Simulate placed props (campfire, work light, spikes, snares).
        self.craft_props_step(s.dt, world);
    }

    pub fn craft_cook_progress(&self) -> Option<f64> {
        self.craft.cook.map(|(_, d)| (d / survival::fauna::cook_seconds()).min(1.0))
    }

    fn craft_props_step(&mut self, dt: f64, world: &World) {
        let mut p_idx = 0;
        while p_idx < self.craft.props.len() {
            let mut p = self.craft.props[p_idx];
            if p.kind == PROP_CAMPFIRE && p.on {
                p.age += dt;
                if p.age >= craft::CAMPFIRE_SECONDS {
                    p.on = false;
                }
            } else if p.kind == PROP_WORK_LIGHT && p.on {
                p.age += dt;
                if p.age >= craft::LIGHT_SECONDS {
                    p.on = false;
                }
            } else if p.kind == PROP_SNARE && !p.on && p.hp > 0.0 {
                let prev_min = (p.age / 60.0).floor() as u32;
                p.age += dt;
                let cur_min = (p.age / 60.0).floor() as u32;
                let mut caught = false;
                for a in self.wildlife.animals.iter_mut() {
                    if a.alive() && a.kind == crate::wildlife::RABBIT && (a.z - p.z).abs() < 25.0 && flat_dist(a.x, a.y, p.x, p.y) < 24.0 {
                        a.hp = 0.0;
                        a.dressed = true;
                        a.dead_age = 999.0;
                        caught = true;
                        break;
                    }
                }
                if !caught && cur_min > prev_min && flat_dist(self.player.x, self.player.y, p.x, p.y) > 300.0 {
                    let near_warren = self.wildlife.animals.iter().any(|a| a.alive() && a.kind == crate::wildlife::RABBIT && flat_dist(a.x, a.y, p.x, p.y) < 600.0);
                    let h = worldgen::hash::mix(self.seed ^ p.id, cur_min);
                    let roll = (h >> 8) as f64 / 16777216.0;
                    if roll < survival::fauna::snare_catch_chance(near_warren, self.clock.hour, self.rain) {
                        caught = true;
                    }
                }
                if caught {
                    p.on = true;
                    self.events.push(crate::survive::Event { kind: EventKind::SnareSprung, x: p.x, y: p.y, z: p.z, amount: 1.0 });
                }
            }
            self.craft.props[p_idx] = p;
            if (p.kind == PROP_SPIKES || p.kind == PROP_SNARE) && p.hp <= 0.0 {
                self.craft.props.remove(p_idx);
            } else {
                p_idx += 1;
            }
        }

        if self.craft.props.is_empty() {
            return;
        }
        // Zombies touching lit campfires burn; zombies touching spike barricades take damage, slow, and wear the spikes.
        for i in 0..self.foes.list.len() {
            let mut z = self.foes.list[i];
            if !z.alive() {
                continue;
            }
            let mut spike_hit = false;
            let mut spike_pos = (0.0, 0.0);
            for pi in 0..self.craft.props.len() {
                let p = self.craft.props[pi];
                if (z.z - p.z).abs() > 45.0 {
                    continue;
                }
                let d = flat_dist(z.x, z.y, p.x, p.y);
                if p.kind == PROP_CAMPFIRE && p.on && d < FIRE_TOUCH {
                    let was = z.burn;
                    z.burn = was.max(4.0);
                    if was <= 0.0 {
                        self.events.push(crate::survive::Event { kind: EventKind::Catches, x: z.x, y: z.y, z: z.z + 30.0, amount: 0.0 });
                    }
                } else if p.kind == PROP_SPIKES && d < SPIKE_TOUCH {
                    spike_hit = true;
                    spike_pos = (p.x, p.y);
                    self.craft.props[pi].hp -= SPIKE_WEAR * dt;
                }
            }
            if spike_hit {
                // Slow zombie slightly by pushing back a fraction of its movement away from spike center.
                let dx = z.x - spike_pos.0;
                let dy = z.y - spike_pos.1;
                let d = (dx * dx + dy * dy).sqrt();
                if d > 0.1 {
                    let push = 8.0 * (1.0 - craft::SPIKE_SLOW) * dt;
                    z.x += (dx / d) * push;
                    z.y += (dy / d) * push;
                }
                let dmg = craft::SPIKE_DPS * dt;
                let last = z.hp <= dmg;
                if !last {
                    z.hp -= dmg;
                }
                self.foes.list[i] = z;
                if last {
                    self.hurt_zombie(world, i, z.hp + 0.001, false, spike_pos.0, spike_pos.1, 0.0, 0.0);
                }
            } else {
                self.foes.list[i] = z;
            }
        }
        self.craft.props.retain(|p| p.kind != PROP_SPIKES || p.hp > 0.0);
    }

    // Whether E held would assemble the blueprint before the player.
    pub fn craft_ready(&self) -> bool {
        match self.craft.target.and_then(|id| self.craft.bp(id)) {
            Some(bp) => craft::all_filled(&bp.filled, &craft::def(bp.recipe)),
            None => false,
        }
    }

    // Handles E press when looking at a blueprint or interactive crafted prop. Returns true if consumed.
    pub fn craft_use_world(&mut self) -> bool {
        if self.bag_open {
            return false;
        }
        if let Some(id) = self.craft.target {
            if self.craft_feed_loose(id) {
                self.craft.active = Some(id);
                return true;
            }
            if self.craft_feed_bag(id) {
                self.craft.active = Some(id);
                return true;
            }
            if let Some(bp) = self.craft.bp(id) {
                let r = craft::def(bp.recipe);
                if craft::all_filled(&bp.filled, &r) {
                    self.craft_start_assemble(id, true);
                    return true;
                } else {
                    self.craft.active = Some(id);
                    self.craft.say("Missing components (press I)");
                    return true;
                }
            }
        }
        if let Some(pid) = self.craft.target_prop {
            if let Some(pos) = self.craft.props.iter().position(|p| p.id == pid) {
                let mut p = self.craft.props[pos];
                if p.kind == PROP_CRATE || p.kind == PROP_BARREL {
                    self.camp_use(p);
                    return true;
                }
                if p.kind == PROP_WORK_LIGHT {
                    if p.age >= craft::LIGHT_SECONDS {
                        // (its batteries are flat)
                        if self.bag.spend(item::BATTERIES, 1) == 0 {
                            self.fort_say("It needs batteries");
                            return true;
                        }
                        p.age = 0.0;
                        p.on = false;
                    }
                    p.on = !p.on;
                    self.craft.props[pos] = p;
                    return true;
                }
                if p.kind == PROP_SNARE {
                    if p.on {
                        let meat_left = self.bag.add(item::RAW_MEAT, 1);
                        if meat_left > 0 {
                            let _ = self.loot.lay(p.x, p.y, p.z, Stack { item: item::RAW_MEAT, count: meat_left }, Vec::new());
                        }
                        let pelt_left = self.bag.add(item::PELT, 1);
                        if pelt_left > 0 {
                            let _ = self.loot.lay(p.x, p.y, p.z, Stack { item: item::PELT, count: pelt_left }, Vec::new());
                        }
                        p.on = false;
                        p.age = 0.0;
                        p.hp -= 1.4;
                        if p.hp <= 0.0 {
                            self.craft.props.remove(pos);
                        } else {
                            self.craft.props[pos] = p;
                        }
                        self.event(EventKind::PickedUp, p.x, p.y, p.z, item::RAW_MEAT as f64);
                        self.craft.say("Collected rabbit from snare");
                    } else {
                        self.craft.say("Snare is set");
                    }
                    return true;
                }
                if p.kind == PROP_CAMPFIRE {
                    if p.on && self.bag.count(item::RAW_MEAT) > 0 {
                        self.craft.cook = Some((p.id, 0.0));
                        return true;
                    }
                    if !p.on || p.age > craft::CAMPFIRE_SECONDS * 0.5 {
                        if self.bag.spend(item::WOOD, 1) == 1 {
                            p.on = true;
                            p.age = 0.0;
                            self.craft.props[pos] = p;
                            self.craft.say("Campfire stoked");
                        } else {
                            self.craft.say("Need 1 Wood to stoke");
                        }
                    } else {
                        p.on = false;
                        self.craft.props[pos] = p;
                        self.craft.say("Campfire doused");
                    }
                    return true;
                }
            }
        }
        false
    }

    pub fn craft_prompt(&self) -> Option<String> {
        if self.dead || !self.player.on_foot || self.bag_open || self.loot.container.is_some() {
            return None;
        }
        if let Some(id) = self.craft.target {
            let bp = self.craft.bp(id)?;
            let r = craft::def(bp.recipe);
            if craft::all_filled(&bp.filled, &r) {
                return Some(format!("Hold E: assemble {}", r.name));
            }
            let mut have = 0u16;
            let mut need = 0u16;
            for k in 0..r.part_count {
                have += bp.filled[k];
                need += r.parts[k].count;
            }
            return Some(format!("{} ({}/{}) - feed part", r.name, have, need));
        }
        if let Some(pid) = self.craft.target_prop {
            let p = self.craft.prop(pid)?;
            if p.kind == PROP_CRATE || p.kind == PROP_BARREL {
                return Some(self.camp_words(p));
            }
            if p.kind == PROP_WORK_LIGHT && p.age >= craft::LIGHT_SECONDS {
                return Some("Put in new batteries".to_string());
            }
            if p.kind == PROP_WORK_LIGHT {
                return Some(if p.on { "Turn off work light".to_string() } else { "Turn on work light".to_string() });
            }
            if p.kind == PROP_SNARE {
                return Some(if p.on { "Collect rabbit from snare".to_string() } else { "Rabbit snare (set)".to_string() });
            }
            if p.kind == PROP_CAMPFIRE {
                if p.on && self.bag.count(item::RAW_MEAT) > 0 {
                    return Some("Hold E: cook raw meat".to_string());
                }
                return Some(if p.on { "Douse / stoke campfire".to_string() } else { "Relight campfire (1 Wood)".to_string() });
            }
        }
        None
    }

    pub fn place_campfire(&mut self, world: &World, x: f64, y: f64) {
        let z = world.surface(x, y);
        self.craft.put_prop(CraftProp { id: 0, kind: PROP_CAMPFIRE, x: x, y: y, z: z, yaw: 0.0, age: 0.0, hp: 100.0, on: true });
    }

    // Console commands: `craft list`, `craft <key>`, `craft feed`, `craft finish`, `craft clear`.
    pub fn craft_command(&mut self, arg: &str) -> String {
        let trimmed = arg.trim();
        if trimmed.is_empty() || trimmed == "list" {
            let mut out = String::from("craft:");
            for i in 0..self.recipes() {
                let r = craft::def(self.recipe(i));
                out.push_str(&format!(" {} ({})", r.key, craft::surface_name(r.surface)));
            }
            return out;
        }
        if trimmed == "feed" {
            let id = match self.craft.active.or(self.craft.target).or_else(|| self.craft.blueprints.last().map(|b| b.id)) {
                Some(i) => i,
                None => return "no active blueprint".to_string(),
            };
            let mut n = 0u32;
            while self.craft_feed_loose(id) || self.craft_feed_bag(id) {
                n += 1;
            }
            return format!("fed {} component stack(s)", n);
        }
        if trimmed == "finish" {
            let id = match self.craft.active.or(self.craft.target).or_else(|| self.craft.blueprints.last().map(|b| b.id)) {
                Some(i) => i,
                None => return "no active blueprint".to_string(),
            };
            let bp = match self.craft.bp(id) {
                Some(b) => *b,
                None => return "no active blueprint".to_string(),
            };
            let r = craft::def(bp.recipe);
            if !craft::all_filled(&bp.filled, &r) {
                return "blueprint still missing components".to_string();
            }
            self.craft_finish_now(id);
            return format!("assembled {}", r.name);
        }
        if trimmed == "clear" {
            let id = match self.craft.active.or(self.craft.target).or_else(|| self.craft.blueprints.last().map(|b| b.id)) {
                Some(i) => i,
                None => return "no active blueprint".to_string(),
            };
            self.craft_refund(id);
            return "refunded blueprint".to_string();
        }
        match craft::find(trimmed) {
            Some(rid) => {
                self.craft.pending_place = Some(rid);
                let r = craft::def(rid);
                format!("placing blueprint: {} ({})", r.name, craft::surface_name(r.surface))
            }
            None => "usage: craft [list | <recipe> | feed | finish | clear]".to_string(),
        }
    }

    // Solid procedural 3D meshes: finished CraftProps, chalk blueprint frames, and filled blueprint sub-parts.
    pub fn craft_solid_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        let was_mat = out.mat;
        for p in self.craft.props.iter() {
            draw_craft_prop(out, p.kind, p.x - ox, p.y - oy, p.z, p.yaw, p.on);
        }
        out.mat = MAT_PLAIN;
        for bp in self.craft.blueprints.iter() {
            let r = craft::def(bp.recipe);
            let x = bp.x - ox;
            let y = bp.y - oy;
            // Subtle flat chalk corner brackets marking the blueprint footprint.
            let col = if craft::all_filled(&bp.filled, &r) { READY_GHOST } else { CHALK };
            draw_chalk_frame(out, x, y, bp.z + 0.35, bp.yaw, 22.0, col);
            // Filled sub-parts snap to solid low-poly item_meshes() geometry.
            for k in 0..r.part_count {
                if bp.filled[k] == 0 {
                    continue;
                }
                let pt_w = Craft::part_world(bp, r.parts[k].off);
                survive_loot::shape(out, pt_w[0] - ox, pt_w[1] - oy, pt_w[2] + 0.25, bp.yaw + r.parts[k].yaw, r.parts[k].item);
            }
        }
        out.mat = was_mat;
    }

    // Translucent ghost batch for draw_dynamic_blend: unfilled blueprint sub-parts (cyan), or ready-to-assemble silhouette (amber).
    pub fn craft_ghost_batch(&self, ox: f64, oy: f64, out: &mut Batch) {
        let was_mat = out.mat;
        out.mat = MAT_PLAIN;
        for bp in self.craft.blueprints.iter() {
            let r = craft::def(bp.recipe);
            let ready = craft::all_filled(&bp.filled, &r);
            if ready {
                let from = out.colors.len();
                match r.out {
                    Output::Prop(kind) => draw_craft_prop(out, kind, bp.x - ox, bp.y - oy, bp.z + 0.4, bp.yaw, false),
                    Output::Item(id, _) => survive_loot::shape(out, bp.x - ox, bp.y - oy, bp.z + 2.0, bp.yaw, id),
                }
                recolor_from(out, from, READY_GHOST);
            } else {
                for k in 0..r.part_count {
                    if bp.filled[k] >= r.parts[k].count {
                        continue;
                    }
                    let pt_w = Craft::part_world(bp, r.parts[k].off);
                    let from = out.colors.len();
                    survive_loot::shape(out, pt_w[0] - ox, pt_w[1] - oy, pt_w[2] + 0.25, bp.yaw + r.parts[k].yaw, r.parts[k].item);
                    recolor_from(out, from, CYAN_GHOST);
                }
            }
        }
        out.mat = was_mat;
    }
}

fn draw_chalk_frame(out: &mut Batch, x: f64, y: f64, z: f64, yaw: f32, half: f64, col: Color) {
    let fx = -(sin(yaw) as f64);
    let fy = -(cos(yaw) as f64);
    let rx = cos(yaw) as f64;
    let ry = -(sin(yaw) as f64);
    let arm = 7.0;
    let w = 0.85;
    for sx in [-1.0f64, 1.0] {
        for sy in [-1.0f64, 1.0] {
            let cx = x + rx * sx * half + fx * sy * half;
            let cy = y + ry * sx * half + fy * sy * half;
            // arm along right
            let a0 = pt(cx - rx * sx * arm, z, cy - ry * sx * arm);
            let a1 = pt(cx, z, cy);
            let a2 = pt(cx + fx * (-sy) * w, z, cy + fy * (-sy) * w);
            let a3 = pt(cx - rx * sx * arm + fx * (-sy) * w, z, cy - ry * sx * arm + fy * (-sy) * w);
            let inside = pt(x, z - 2.0, y);
            quad_pts(out, a0, a1, a2, a3, inside, col);
            // arm along forward
            let b0 = pt(cx - fx * sy * arm, z, cy - fy * sy * arm);
            let b1 = pt(cx, z, cy);
            let b2 = pt(cx + rx * (-sx) * w, z, cy + ry * (-sx) * w);
            let b3 = pt(cx - fx * sy * arm + rx * (-sx) * w, z, cy - fy * sy * arm + ry * (-sx) * w);
            quad_pts(out, b0, b1, b2, b3, inside, col);
        }
    }
}

pub fn draw_craft_prop(out: &mut Batch, kind: u8, x: f64, y: f64, z: f64, yaw: f32, on: bool) {
    let wood = Color::rgb(138, 94, 52);
    let dark_wood = Color::rgb(96, 66, 38);
    let stone = Color::rgb(112, 114, 118);
    let steel = Color::rgb(122, 128, 136);
    let dark = Color::rgb(46, 48, 54);
    let ember = Color::rgb(255, 130, 38);
    let bulb = Color::rgb(255, 240, 185);
    match kind {
        PROP_CAMPFIRE => {
            out.mat = MAT_PLAIN;
            for k in 0..7 {
                let a = (k as f32) * fang::math::TWO_PI / 7.0;
                let sx = x + (cos(a) as f64) * 14.0;
                let sy = y + (sin(a) as f64) * 14.0;
                prism(out, sx, sy, z, 4.2, 4.5, 6, true, stone);
            }
            out.mat = MAT_WOOD;
            slab(out, x, y, z + 0.5, yaw, 0.0, 22.0, 3.8, 3.4, dark_wood);
            slab(out, x, y, z + 2.0, yaw + 1.05, 0.0, 22.0, 3.8, 3.4, wood);
            slab(out, x, y, z + 3.2, yaw + 2.1, 0.0, 20.0, 3.4, 3.0, dark_wood);
            if on {
                out.mat = mat_lamp_lit();
                prism(out, x, y, z + 2.0, 6.2, 3.8, 6, true, ember);
            }
            out.mat = MAT_PLAIN;
        }
        PROP_WORK_LIGHT => {
            out.mat = MAT_PLAIN;
            for k in 0..3 {
                let a = yaw + (k as f32) * fang::math::TWO_PI / 3.0;
                slab(out, x, y, z, a, 5.0, 12.0, 2.0, 2.0, dark);
            }
            prism(out, x, y, z + 1.0, 1.4, 32.0, 6, true, steel);
            slab(out, x, y, z + 2.0, yaw, 0.0, 9.0, 7.0, 6.0, Color::rgb(68, 76, 86)); // battery pack
            slab(out, x, y, z + 31.0, yaw, 0.0, 10.0, 8.0, 6.5, steel); // housing
            if on {
                out.mat = mat_lamp_lit();
                slab(out, x, y, z + 32.0, yaw, 5.2, 1.8, 6.5, 4.8, bulb);
            } else {
                slab(out, x, y, z + 32.0, yaw, 5.2, 1.8, 6.5, 4.8, Color::rgb(130, 134, 140));
            }
            out.mat = MAT_PLAIN;
        }
        PROP_BARREL | PROP_CRATE => crate::survive_camp::draw_prop(out, kind, x, y, z, yaw),
        PROP_SNARE => {
            out.mat = MAT_WOOD;
            prism(out, x, y, z, 1.3, 18.0, 5, true, dark_wood);
            slab(out, x, y, z + 15.0, yaw, 6.0, 14.0, 1.6, 1.6, wood);
            slab(out, x, y, z + 8.0, yaw, 10.0, 2.0, 1.4, 14.0, wood);
            out.mat = MAT_PLAIN;
            let twine = Color::rgb(186, 166, 122);
            slab(out, x, y, z + 0.8, yaw, 10.0, 12.0, 0.8, 0.8, twine);
            slab(out, x, y, z + 0.8, yaw + 1.57, 10.0, 12.0, 0.8, 0.8, twine);
            if on {
                // Caught rabbit curled inside the sprung snare.
                let fx = -(sin(yaw) as f64);
                let fy = -(cos(yaw) as f64);
                let rx = x + fx * 10.0;
                let ry = y + fy * 10.0;
                slab(out, rx, ry, z + 0.5, yaw, 0.0, 12.0, 7.5, 6.0, Color::rgb(136, 117, 95));
                slab(out, rx, ry, z + 2.5, yaw, 5.5, 3.0, 3.5, 3.5, Color::rgb(214, 206, 192));
            }
        }
        PROP_SPIKES => {
            out.mat = MAT_WOOD;
            // (slab turns the other way than a gaze does)
            slab(out, x, y, z + 4.0, -yaw, 0.0, 44.0, 5.0, 5.0, dark_wood);
            for k in 0..5 {
                let off = -16.0 + (k as f64) * 8.0;
                let rx = cos(yaw) as f64;
                let ry = -(sin(yaw) as f64);
                let sx = x + rx * off;
                let sy = y + ry * off;
                prism(out, sx, sy, z, 2.4, 24.0, 5, true, wood);
                out.mat = MAT_PLAIN;
                prism(out, sx, sy, z + 24.0, 1.3, 4.0, 4, true, steel);
                out.mat = MAT_WOOD;
            }
            out.mat = MAT_PLAIN;
        }
        _ => {
            // PROP_WORKBENCH
            out.mat = MAT_WOOD;
            let turn = -yaw; // (slab turns the other way than a gaze does)
            slab(out, x, y, z + 22.0, turn, 0.0, 54.0, 26.0, 4.0, wood);
            slab(out, x, y, z + 6.0, turn, 0.0, 48.0, 20.0, 2.2, dark_wood);
            let fx = -(sin(yaw) as f64);
            let fy = -(cos(yaw) as f64);
            let rx = cos(yaw) as f64;
            let ry = -(sin(yaw) as f64);
            for sx in [-22.0f64, 22.0] {
                for sy in [-10.0f64, 10.0] {
                    slab(out, x + rx * sx + fx * sy, y + ry * sx + fy * sy, z, turn, 0.0, 4.0, 4.0, 22.0, dark_wood);
                }
            }
            out.mat = MAT_PLAIN;
            slab(out, x + rx * 20.0, y + ry * 20.0, z + 26.0, turn, 0.0, 7.0, 6.0, 4.5, steel); // vise
        }
    }
}

fn mat_lamp_lit() -> u8 {
    crate::mats::MAT_LAMP + MAT_LIT
}
