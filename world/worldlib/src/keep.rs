// keep - what stays of the world round what the player has built. A new life has whole houses, shut doors and nothing built; but within
// ROUND of a block, or of what a house is made fast with (survive_fortify.rs), all is left as it was: the blocks and the pieces, the walls,
// doors and furniture of the houses there, what was felled, and what lies on the ground. What was crafted to stand in the world, and the
// blueprints, stay too, but nothing round them. Only the bars and beams that held doors from inside are off, since one begins outside
// (`unbarred`). The same as text is what a host writes to a file, so that it is there when the game is
// started again (worldvk's basefile.rs). With nothing built there is nothing to keep, and every world is as it was without this.
//
// The text, one thing a line, every number written so that it is read as the same one:
//   world NAME SWITCHES                                     which world it is of: in another one nothing of it is taken
//   block KIND X Y UX UY Z FOOT TURN OVER LEFT              a cube, or a piece of a house of one's own (survival::framing),
//   frame KIND X Y UX UY Z FOOT TURN OVER LEFT FED FED FED PROGRESS
//                                                           and what was brought to the plan of one, or of its next stage
//   broken KIND X Y UX UY Z FOOT TURN OVER LEFT             a piece of such a house as it was before it was broken (survive_mend.rs)
//   door LOTX LOTY N FRONT OPEN HP BARRED MENDS
//   wall LOTX LOTY FLOOR DOOR FRONT ALONG LO HI T0 T1 Z0 Z1 SIDE LEFT
//   fort LOTX LOTY KIND FLOOR DOOR FRONT ALONG LO HI T0 T1 Z0 Z1 SIDE LOW STAGE HP WHOLE PLANNED FED FED FED PROGRESS ON X Y Z
//   piece LOTX LOTY KIND FLOOR X Y LEFT
//   prop KIND X Y Z YAW AGE HP ON                           a crafted thing (survive_craft.rs),
//   water DRINKS                                            what is in the barrel of the `prop` line before it,
//   plan RECIPE X Y Z YAW FED FED FED PROGRESS              and a blueprint of one
//   ruin LOTX LOTY                                          a house that came down: its removal from the edits comes with it
//   felled KIND X Y R
//   hull X Y Z UX UY HU HV HIGH                             a petrol pump that has gone up (survive_blast.rs): it goes up no more
//   lies COUNT X Y Z NAME
//   in COUNT X Y TURNED NAME                                a thing in the garment of the `lies` line before it, or the crate of the
//                                                           `prop` line, and its cell there
//   log X Y Z UX UY R CUT HIGH CROWN CROWNR REST GONE AT LEFT N PART FIRST END SNAPS AX AY AZ
//       [TX TY H HEIGHT SPREAD SPECIES VARIANT TURN LEAFR LEAFG LEAFB BARKR BARKG BARKB THIN]
//                                                           a felled tree (logs.rs), or a part of one, on one line, the second part for a
//                                                           branching one: the tree has N lengths, of which part PART has those from FIRST to
//                                                           before END; SNAPS is the length before which it is still to break (0: none), AX AY AZ
//                                                           the lower rim of a part's lower end. It is there only with its `felled` line, and
//                                                           it has come down

use std::str::SplitWhitespace;

use fang::color::Color;
use survival::bag::{self, Entry, Stack, INSIDE};
use survival::building;
use survival::camp;
use survival::craft;
use survival::framing;
use survival::item;
use survival::structure;
use survival::timber;
use worldgen::edits;

use crate::blocks::{Built, Plan};
use crate::breakwall::WallHole;
use crate::doors::{Burnt, DoorRecord};
use crate::eztree;
use crate::game::Game;
use crate::grove::GroveTree;
use crate::housewalk::Cut;
use crate::logs::{Log, Off, FALLS};
use crate::roofs::{self, RoofHole};
use crate::survive_blast::Hull;
use crate::survive_camp::{self, Store};
use crate::survive_craft::{Blueprint, CraftProp};
use crate::survive_fortify::Fort;
use crate::survive_loot::Ground;
use crate::survive_raise::bars_off;
use crate::town;
use crate::world::World;
use crate::wreck::Wreck;

const AGES: f64 = 15.0; // seconds: the age of a campfire or a lamp is kept in such steps
pub const ROUND: f64 = 1200.0; // game units: 36 m
const MOST_LYING: usize = 400; // stacks

fn bit(b: bool) -> u8 {
    if b { 1 } else { 0 }
}

// The next number of a line, if it is a sound one.
fn number(w: &mut SplitWhitespace) -> Option<f64> {
    let v = w.next()?.parse::<f64>().ok()?;
    if v.is_finite() && v.abs() < 1.0e9 { Some(v) } else { None }
}

fn whole(w: &mut SplitWhitespace, most: f64) -> Option<u32> {
    let v = number(w)?;
    if v >= 0.0 && v <= most && v.floor() == v { Some(v as u32) } else { None }
}

fn flag(w: &mut SplitWhitespace) -> Option<bool> {
    Some(whole(w, 1.0)? == 1)
}

fn block_of(w: &mut SplitWhitespace) -> Option<Built> {
    let kind = whole(w, 255.0).map(|k| k as u8).filter(|k| building::known(*k))?;
    let b = Built {
        kind: kind,
        x: number(w)?,
        y: number(w)?,
        ux: number(w)?,
        uy: number(w)?,
        z: number(w)?,
        foot: number(w)?,
        turn: whole(w, if framing::is(kind) { 255.0 } else { 3.0 })? as u8,
        over: flag(w)?,
        left: number(w)?,
        hid: 0,
    };
    if (b.ux * b.ux + b.uy * b.uy - 1.0).abs() < 1.0e-3 && b.left > 0.0 && b.left <= 1.0 { Some(b) } else { None }
}

fn frame_of(w: &mut SplitWhitespace) -> Option<Plan> {
    let b = block_of(w)?;
    if !b.framed() || framing::stage_of(b.kind) > framing::stages(framing::kind_of(b.kind)) {
        return None;
    }
    let mut p = Plan { b: b, filled: [0; structure::MAX_PARTS], progress: 0.0 };
    let s = p.stage();
    for k in 0..structure::MAX_PARTS {
        p.filled[k] = whole(w, s.parts[k].count as f64)? as u16;
    }
    p.progress = number(w)?.max(0.0).min(s.seconds);
    if p.fed() { Some(p) } else { None }
}

fn block_text(b: &Built) -> String {
    format!("{} {} {} {} {} {} {} {} {} {}", b.kind, b.x, b.y, b.ux, b.uy, b.z, b.foot, b.turn, bit(b.over), b.left)
}

fn door_of(w: &mut SplitWhitespace) -> Option<DoorRecord> {
    Some(DoorRecord { lot_x: number(w)?, lot_y: number(w)?, n: whole(w, 1000.0)? as usize, front: flag(w)?, open: flag(w)?, hp: number(w)?, barred: flag(w)?, mends: whole(w, 255.0)? as u8 })
}

fn cut_of(w: &mut SplitWhitespace) -> Option<Cut> {
    let cut = Cut { floor: whole(w, 100.0)? as usize, door: flag(w)?, front: flag(w)?, along_i: flag(w)?, lo: number(w)?, hi: number(w)?, t0: number(w)?, t1: number(w)?, z0: number(w)?, z1: number(w)?, side: number(w)? as i32 };
    if cut.side < -1 || cut.side > 3 { None } else { Some(cut) }
}

fn cut_text(c: &Cut) -> String {
    format!("{} {} {} {} {} {} {} {} {} {} {}", c.floor, bit(c.door), bit(c.front), bit(c.along_i), c.lo, c.hi, c.t0, c.t1, c.z0, c.z1, c.side)
}

fn wall_of(w: &mut SplitWhitespace) -> Option<WallHole> {
    let (lot_x, lot_y) = (number(w)?, number(w)?);
    let cut = cut_of(w)?;
    Some(WallHole { lot_x: lot_x, lot_y: lot_y, cut: cut, left: number(w)? })
}

fn hole_of(w: &mut SplitWhitespace) -> Option<RoofHole> {
    let h = RoofHole::from_fields(number(w)?, number(w)?, number(w)?, number(w)?, number(w)?, number(w)?, number(w)?, number(w)?);
    if h.is_sound() { Some(h) } else { None }
}

// A piece that could stand so: no more stages than there are, as strong as they are, and no more brought than the next one takes.
fn fort_of(w: &mut SplitWhitespace) -> Option<Fort> {
    let (lot_x, lot_y) = (number(w)?, number(w)?);
    let kind = whole(w, (structure::KINDS - 1) as f64)? as u8;
    let cut = cut_of(w)?;
    let mut f = Fort { id: 0, lot_x: lot_x, lot_y: lot_y, kind: kind, cut: cut, low: flag(w)?, stage: whole(w, structure::stages(kind) as f64)? as u8, hp: number(w)?, whole: number(w)?, planned: flag(w)?, filled: [0; structure::MAX_PARTS], progress: 0.0, on: false, x: 0.0, y: 0.0, z: 0.0 };
    let next = f.next();
    for k in 0..structure::MAX_PARTS {
        f.filled[k] = whole(w, if f.planned { next.parts[k].count as f64 } else { 0.0 })? as u16;
    }
    f.progress = number(w)?.max(0.0).min(next.seconds);
    f.on = flag(w)?;
    f.x = number(w)?;
    f.y = number(w)?;
    f.z = number(w)?;
    let most = structure::strength(kind, f.stage);
    let stands = f.hp <= f.whole && f.whole <= most && structure::standing(kind, f.hp) == f.stage && (f.stage == 0) == (f.hp <= 0.0);
    if stands && (f.stage > 0 || f.planned) && !(f.planned && f.stage >= structure::stages(kind)) { Some(f) } else { None }
}

fn prop_of(w: &mut SplitWhitespace) -> Option<CraftProp> {
    let p = CraftProp { id: 0, kind: whole(w, (craft::PROPS - 1) as f64)? as u8, x: number(w)?, y: number(w)?, z: number(w)?, yaw: number(w)? as f32, age: number(w)?, hp: number(w)?, on: flag(w)? };
    if p.age >= 0.0 && p.hp > 0.0 && p.hp <= camp::bears(p.kind) { Some(p) } else { None }
}

fn plan_of(w: &mut SplitWhitespace) -> Option<Blueprint> {
    let recipe = whole(w, (craft::ALL - 1) as f64)? as u8;
    let r = craft::def(recipe);
    let mut b = Blueprint { id: 0, recipe: recipe, x: number(w)?, y: number(w)?, z: number(w)?, yaw: number(w)? as f32, filled: [0; craft::MAX_PARTS], progress: 0.0, noise_step: 0 };
    for k in 0..craft::MAX_PARTS {
        b.filled[k] = whole(w, if k < r.part_count { r.parts[k].count as f64 } else { 0.0 })? as u16;
    }
    b.progress = number(w)?.max(0.0).min(r.seconds);
    Some(b)
}

fn hull_of(w: &mut SplitWhitespace) -> Option<Hull> {
    let h = Hull { x: number(w)?, y: number(w)?, z: number(w)?, ux: number(w)?, uy: number(w)?, hu: number(w)?, hv: number(w)?, high: number(w)? };
    if (h.ux * h.ux + h.uy * h.uy - 1.0).abs() < 1.0e-3 && h.hu > 0.0 && h.hv > 0.0 && h.high > 0.0 { Some(h) } else { None }
}

fn piece_of(w: &mut SplitWhitespace) -> Option<Wreck> {
    Some(Wreck { lot_x: number(w)?, lot_y: number(w)?, kind: whole(w, 255.0)? as u8, floor: whole(w, 100.0)? as usize, x: number(w)?, y: number(w)?, left: number(w)? })
}

fn felled_of(w: &mut SplitWhitespace) -> Option<edits::Removal> {
    Some(edits::Removal { kind: whole(w, edits::HEDGE as f64)? as u8, x: number(w)?, y: number(w)?, r: number(w)?.max(0.0).min(100.0), line: 0 })
}

fn lying_of(w: &mut SplitWhitespace) -> Option<Ground> {
    let count = whole(w, 60000.0)? as u16;
    let (x, y, z) = (number(w)?, number(w)?, number(w)?);
    let id = item_of(w)?;
    if count > 0 { Some(Ground { id: 0, x: x, y: y, z: z, stack: Stack { item: id, count: count }, cargo: Vec::new() }) } else { None }
}

// What lies in a garment.
fn packed_of(w: &mut SplitWhitespace) -> Option<Entry> {
    let count = whole(w, 60000.0)? as u16;
    let (x, y) = (whole(w, 255.0)? as u8, whole(w, 255.0)? as u8);
    let turned = flag(w)?;
    let id = item_of(w)?;
    if count > 0 && count <= bag::stack(id) { Some(Entry { item: id, count: count, place: INSIDE, x: x, y: y, turned: turned }) } else { None }
}

fn colour_of(w: &mut SplitWhitespace) -> Option<Color> {
    Some(Color { r: whole(w, 255.0)? as u8, g: whole(w, 255.0)? as u8, b: whole(w, 255.0)? as u8 })
}

fn tree_of(w: &mut SplitWhitespace) -> Option<GroveTree> {
    let t = GroveTree {
        x: number(w)? as f32,
        y: number(w)? as f32,
        h: number(w)? as f32,
        height: number(w)? as f32,
        spread: number(w)? as f32,
        species: whole(w, (eztree::SPECIES - 1) as f64)? as u8,
        variant: whole(w, (eztree::VARIANTS - 1) as f64)? as u8,
        turn: whole(w, 255.0)? as u8,
        leaf: colour_of(w)?,
        bark: colour_of(w)?,
        thin: number(w)? as f32,
    };
    let sound = t.height > 0.0 && t.height < 2000.0 && t.spread > 0.0 && t.spread < 100.0 && t.thin >= 0.0 && t.thin <= 1.0;
    if sound { Some(t) } else { None }
}

fn log_of(w: &mut SplitWhitespace) -> Option<Log> {
    let (x, y, z) = (number(w)?, number(w)?, number(w)?);
    let (ux, uy) = (number(w)?, number(w)?);
    let (r, cut, high) = (number(w)?, number(w)?, number(w)?);
    let (crown, crown_r, rest) = (number(w)?, number(w)?, number(w)?);
    let sound = (ux * ux + uy * uy - 1.0).abs() < 1.0e-3 && r > 0.0 && r < 200.0 && cut >= timber::STUMP.0 && cut <= timber::STUMP.1 && high >= 40.0 && high < 3000.0;
    if !sound || crown < 0.0 || crown > high || crown_r < 0.0 || crown_r > 1000.0 || rest < 0.05 || rest > 2.8 {
        return None;
    }
    let gone = whole(w, 65535.0)? as u16;
    let at = whole(w, 255.0)? as u8;
    let left = number(w)?;
    let n = whole(w, 8.0)? as u8;
    let part = whole(w, (timber::PARTS - 1) as f64)? as u8;
    let (first, end, snaps) = (whole(w, 8.0)? as u8, whole(w, 8.0)? as u8, whole(w, 8.0)? as u8);
    let mut off = Off::none();
    off.at = [number(w)?, number(w)?, number(w)?];
    // (the lengths of a tree of this height, or one fewer or two more where it was to break; a part on the stump begins at it)
    let usual = timber::lengths(high);
    let lengths = n >= 2 && n + 1 >= usual && n <= usual + 2 && first < end && end <= n && (part > 0 || first == 0) && (snaps == 0 || snaps > first && snaps < end);
    if !lengths || (part == 0 && rest > 2.3) || gone as u32 >= 1u32 << (n as u32) || at >= n || left < 0.0 || left > 1.0 {
        return None;
    }
    let mut rest_of = w.clone();
    let post = match rest_of.next() {
        Some("post") => if whole(&mut rest_of, 1.0)? > 0 { 1 } else { -1 },
        _ => 0,
    };
    let tree = if post == 0 && w.clone().next().is_some() { Some(tree_of(w)?) } else { None };
    Some(Log { x: x, y: y, part: part, z: z, ux: ux, uy: uy, r: r, cut: cut, high: high, crown: crown, crown_r: crown_r, rest: rest, takes: 0.0, age: 0.0, told: FALLS, n: n, first: first, end: end, gone: gone, snaps: snaps, at: at, left: left, off: off, post: post, flight: None, tree: tree, burnt: false }.landed())
}

fn burnt_of(w: &mut SplitWhitespace) -> Option<Burnt> {
    let (lot_x, lot_y) = (number(w)?, number(w)?);
    Some(Burnt { lot_x: lot_x, lot_y: lot_y, floor: whole(w, 255.0)? as u8, i: whole(w, 255.0)? as u8, j: whole(w, 255.0)? as u8 })
}

fn log_text(l: &Log) -> String {
    // (one in flight is kept as if it stopped there: what holds it is asked again when it is read)
    let l = &l.rested();
    // (a black log has a word of its own)
    let mut s = format!("{} {} {} {} {} {} {} {} {} {} {} {} {} {} {}", if l.burnt { "blacklog" } else { "log" }, l.x, l.y, l.z, l.ux, l.uy, l.r, l.cut, l.high, l.crown, l.crown_r, l.rest, l.gone, l.at, l.left);
    s.push_str(&format!(" {} {} {} {} {} {} {} {}", l.n, l.part, l.first, l.end, l.snaps, l.off.at[0], l.off.at[1], l.off.at[2]));
    if let Some(t) = &l.tree {
        s.push_str(&format!(" {} {} {} {} {} {} {} {}", t.x as f64, t.y as f64, t.h as f64, t.height as f64, t.spread as f64, t.species, t.variant, t.turn));
        s.push_str(&format!(" {} {} {} {} {} {} {}", t.leaf.r, t.leaf.g, t.leaf.b, t.bark.r, t.bark.g, t.bark.b, t.thin as f64));
    }
    if l.post != 0 {
        s.push_str(if l.post > 0 { " post 1" } else { " post 0" });
    }
    s.push('\n');
    s
}

// Puts it into the garment, if it goes there: no line makes a pack that could not have been packed.
fn pack_in(g: &mut Ground, e: Entry) {
    g.cargo.push(e);
    if !bag::packed(g.stack.item, g.stack.count, &g.cargo) {
        let _ = g.cargo.pop();
    }
}

// The thing the rest of a line names.
fn item_of(w: &mut SplitWhitespace) -> Option<item::ItemId> {
    let mut name = String::new();
    for part in w {
        if name.len() > 0 {
            name.push(' ');
        }
        name.push_str(part);
    }
    let mut id = 0;
    while (id as usize) < item::COUNT {
        if item::def(id).name == name {
            return Some(id);
        }
        id += 1;
    }
    None
}

// A door of one's own as a new life or a new session finds it. Whoever barred it from inside begins outside, and nobody is in there who
// could open: the bars are off and it is shut, as worn as it was.
fn unbarred(b: Built) -> Built {
    let mut b = b;
    if b.framed() && framing::kind_of(b.kind) == framing::DOORWAY && framing::stage_of(b.kind) == framing::BARRED {
        b.left = bars_off(&b);
        b.kind = framing::code(framing::DOORWAY, framing::HUNG);
        b.turn = 0;
    }
    b
}

impl World {
    // Is (x, y) near enough to something built that it stays as it is?
    pub fn is_kept(&self, x: f64, y: f64) -> bool {
        self.blocks.list.iter().any(|b| (b.x - x) * (b.x - x) + (b.y - y) * (b.y - y) < ROUND * ROUND)
            || self.blocks.plans.iter().any(|p| p.fed() && (p.b.x - x) * (p.b.x - x) + (p.b.y - y) * (p.b.y - y) < ROUND * ROUND)
            || self.doors.forts.iter().any(|f| f.counts() && (f.x - x) * (f.x - x) + (f.y - y) * (f.y - y) < ROUND * ROUND)
    }

    // Which world this is, as a word and its switches: things kept in one do not belong in another.
    pub fn mark(&self) -> String {
        let mut s = String::new();
        for i in 0..self.seed.len {
            s.push(self.seed.name[i] as char);
        }
        s.push_str(&format!(" {} {} {} {} {} {} {}", bit(self.organic), bit(self.grown), self.island, bit(self.relief), bit(self.rivers), bit(self.sea), bit(self.roads)));
        if self.seed.larges > 0 {
            s.push_str(" large");
        }
        s
    }

    // A new life: all is whole and shut again, but for what is round something built.
    pub fn renew(&mut self) {
        self.raise_ruins(false);
        if !self.has_built() {
            self.reset_doors();
            return;
        }
        let blocks = self.blocks.list.clone();
        let mut plans = self.blocks.plans.clone();
        plans.retain(|p| p.fed());
        let mut doors = self.doors.list.clone();
        let mut walls = self.doors.holes.clone();
        let mut open = self.doors.roofs.clone();
        let mut pieces = self.doors.wrecks.clone();
        let mut forts = self.doors.forts.clone();
        let mut burnt = self.doors.burnt.clone();
        let mut doused = self.doors.doused.clone();
        forts.retain(|f| self.is_kept(f.x, f.y));
        // (the house of a piece stays as a whole, however long it is)
        let lots: Vec<(f64, f64)> = forts.iter().map(|f| (f.lot_x, f.lot_y)).collect();
        doors.retain(|r| self.is_kept(r.lot_x, r.lot_y) || lots.iter().any(|l| l.0 == r.lot_x && l.1 == r.lot_y));
        walls.retain(|r| self.is_kept(r.lot_x, r.lot_y) || lots.iter().any(|l| l.0 == r.lot_x && l.1 == r.lot_y));
        open.retain(|r| self.is_kept(r.lot_x, r.lot_y) || lots.iter().any(|l| l.0 == r.lot_x && l.1 == r.lot_y));
        pieces.retain(|r| self.is_kept(r.lot_x, r.lot_y) || lots.iter().any(|l| l.0 == r.lot_x && l.1 == r.lot_y));
        burnt.retain(|r| self.is_kept(r.lot_x, r.lot_y) || lots.iter().any(|l| l.0 == r.lot_x && l.1 == r.lot_y));
        doused.retain(|r| self.is_kept(r.lot_x, r.lot_y) || lots.iter().any(|l| l.0 == r.lot_x && l.1 == r.lot_y));
        self.reset_doors();
        self.put_burnt(burnt, doused);
        self.put_kept(blocks, plans, doors, walls, open, pieces, forts);
    }

    // What of its houses is black, in a world that has nothing of the kind.
    fn put_burnt(&mut self, burnt: Vec<Burnt>, doused: Vec<Burnt>) {
        for i in 0..self.slots.len() {
            let (cx, cy) = (self.slots[i].cx, self.slots[i].cy);
            if self.slots[i].live && burnt.iter().any(|l| (((l.lot_x / 1000.0).floor() as i32) - cx).abs() <= 1 && (((l.lot_y / 1000.0).floor() as i32) - cy).abs() <= 1) {
                self.slots[i].stale = true;
            }
        }
        self.doors.burnt = burnt;
        self.doors.doused = doused;
    }

    // Does something stand in this world that a player built, or was something brought for it?
    fn has_built(&self) -> bool {
        self.blocks.any() || self.blocks.plans.iter().any(|p| p.fed()) || self.doors.forts.iter().any(|f| f.counts())
    }

    // Puts what was kept into a world that has nothing of the kind.
    fn put_kept(&mut self, blocks: Vec<Built>, plans: Vec<Plan>, doors: Vec<DoorRecord>, walls: Vec<WallHole>, open: Vec<RoofHole>, pieces: Vec<Wreck>, forts: Vec<Fort>) {
        for b in blocks {
            self.blocks.add(unbarred(b));
        }
        self.blocks.settle();
        for p in plans {
            // (what goes on a piece only on that one)
            let n = framing::stage_of(p.b.kind);
            let fits = match self.blocks.at(p.b.x, p.b.y, p.b.z).map(|i| self.blocks.list[i].kind) {
                Some(k) => framing::is(k) && n > 1 && framing::stage_of(k) == n - 1,
                None => n == 1,
            };
            if fits && self.blocks.plan_at(&p.b).is_none() {
                self.blocks.plans.push(p);
            }
        }
        // the houses there are made again with it
        let mut lots: Vec<(f64, f64)> = Vec::new();
        for r in doors.iter() {
            lots.push((r.lot_x, r.lot_y));
        }
        for r in walls.iter() {
            lots.push((r.lot_x, r.lot_y));
        }
        for r in open.iter() {
            lots.push((r.lot_x, r.lot_y));
        }
        for r in pieces.iter() {
            lots.push((r.lot_x, r.lot_y));
            self.plan_again(r.lot_x, r.lot_y);
        }
        self.doors.list = doors;
        self.doors.set_holes(walls);
        self.doors.roofs = open;
        self.doors.roofs.truncate(roofs::MOST);
        self.doors.wrecks = pieces;
        for mut f in forts {
            lots.push((f.lot_x, f.lot_y));
            // (a beam is lifted, for the same reason as bars are off: it leans beside the door)
            f.on = f.on && f.kind != structure::BAR;
            let _ = self.add_fort(f);
        }
        for i in 0..self.slots.len() {
            let (cx, cy) = (self.slots[i].cx, self.slots[i].cy);
            // (a closed house may be drawn by the chunk next to its lot's)
            if self.slots[i].live && lots.iter().any(|l| (((l.0 / 1000.0).floor() as i32) - cx).abs() <= 1 && (((l.1 / 1000.0).floor() as i32) - cy).abs() <= 1) {
                self.slots[i].stale = true;
            }
        }
    }
}

impl Game {
    // Which world and which mode a base is of: hardcore has one of its own, without the cubes of arcade.
    pub fn mark(&self) -> String {
        let mut s = self.world.mark();
        if self.mode.number != 0 {
            s.push(' ');
            s.push_str(self.mode.key);
        }
        s
    }

    // What is kept, as text; empty if nothing is built, and nothing that was can be mended.
    pub fn kept(&self) -> String {
        let w = &self.world;
        let mut s = String::new();
        let crafted = self.survival.as_ref().map(|v| v.craft.props.len() > 0 || v.craft.blueprints.iter().any(|b| b.filled.iter().any(|n| *n > 0))).unwrap_or(false);
        let mends = self.survival.as_ref().map(|v| v.mode.voxel_build && v.raise.lost.len() > 0).unwrap_or(false);
        if !w.has_built() && !crafted && !mends {
            return s;
        }
        let lot = |x: f64, y: f64| -> bool { w.is_kept(x, y) || w.doors.forts.iter().any(|f| f.counts() && f.lot_x == x && f.lot_y == y) };
        s.push_str(&format!("world {}\n", self.mark()));
        for b in w.blocks.list.iter() {
            s.push_str(&format!("block {}\n", block_text(b)));
        }
        for p in w.blocks.plans.iter().filter(|p| p.fed()) {
            s.push_str(&format!("frame {} {} {} {} {}\n", block_text(&p.b), p.filled[0], p.filled[1], p.filled[2], p.progress));
        }
        for r in w.doors.list.iter() {
            if lot(r.lot_x, r.lot_y) {
                s.push_str(&format!("door {} {} {} {} {} {} {} {}\n", r.lot_x, r.lot_y, r.n, bit(r.front), bit(r.open), r.hp, bit(r.barred), r.mends));
            }
        }
        for r in w.doors.holes.iter() {
            if lot(r.lot_x, r.lot_y) {
                s.push_str(&format!("wall {} {} {} {}\n", r.lot_x, r.lot_y, cut_text(&r.cut), r.left));
            }
        }
        for h in w.doors.roofs.iter() {
            if lot(h.lot_x, h.lot_y) {
                s.push_str(&format!("roof {} {} {} {} {} {} {} {}\n", h.lot_x, h.lot_y, h.a, h.f, h.ua, h.uf, h.long, h.wide));
            }
        }
        for (word, list) in [("burnt", &w.doors.burnt), ("doused", &w.doors.doused)] {
            for r in list.iter() {
                if lot(r.lot_x, r.lot_y) {
                    s.push_str(&format!("{} {} {} {} {} {}\n", word, r.lot_x, r.lot_y, r.floor, r.i, r.j));
                }
            }
        }
        for f in w.doors.forts.iter() {
            if w.is_kept(f.x, f.y) {
                s.push_str(&format!("fort {} {} {} {} {} {} {} {}", f.lot_x, f.lot_y, f.kind, cut_text(&f.cut), bit(f.low), f.stage, f.hp, f.whole));
                s.push_str(&format!(" {} {} {} {} {} {} {} {} {}\n", bit(f.planned), f.filled[0], f.filled[1], f.filled[2], f.progress, bit(f.on), f.x, f.y, f.z));
            }
        }
        for r in w.doors.wrecks.iter() {
            if lot(r.lot_x, r.lot_y) {
                s.push_str(&format!("piece {} {} {} {} {} {} {}\n", r.lot_x, r.lot_y, r.kind, r.floor, r.x, r.y, r.left));
            }
        }
        // (a house that came down, or is about to, by something built: its removal comes with it)
        for r in w.ruins.list.iter() {
            if w.is_kept(r.x, r.y) {
                // (with how much of it had burnt, if any had)
                let burnt = if r.burnt > 0.0 { format!(" {}", r.burnt) } else { String::new() };
                s.push_str(&format!("ruin {} {}{}\n", r.spec.lcx, r.spec.lcy, burnt));
            }
        }
        for c in w.ruins.cracks.iter() {
            let (x, y) = town::house_centre(&c.spec);
            if w.is_kept(x, y) {
                s.push_str(&format!("ruin {} {}\n", c.spec.lcx, c.spec.lcy));
            }
        }
        // (those with a line are the edits file's own)
        for r in w.cache.edits.removals.iter() {
            if r.line == 0 && r.kind <= edits::HEDGE && w.is_kept(r.x, r.y) {
                s.push_str(&format!("felled {} {} {} {}\n", r.kind, r.x, r.y, r.r));
            }
        }
        for l in w.logs.list.iter() {
            if w.is_kept(l.x, l.y) {
                s.push_str(&log_text(l));
            }
        }
        if let Some(v) = &self.survival {
            // (T mends only where it is for the cubes otherwise)
            for b in v.raise.lost.iter().filter(|_b| v.mode.voxel_build) {
                s.push_str(&format!("broken {}\n", block_text(b)));
            }
            for p in v.craft.props.iter() {
                // (its age in steps, or the file would be written again and again for a fire that burns)
                s.push_str(&format!("prop {} {} {} {} {} {} {} {}\n", p.kind, p.x, p.y, p.z, p.yaw, (p.age / AGES).floor() * AGES, p.hp, bit(p.on)));
                if let Some(k) = v.camp.store_of(p.id) {
                    // (in quarters, for the same reason)
                    let water = (v.camp.stores[k].water * 4.0).floor() * 0.25;
                    if water > 0.0 {
                        s.push_str(&format!("water {}\n", water));
                    }
                    for e in v.camp.stores[k].g.cargo.iter() {
                        s.push_str(&format!("in {} {} {} {} {}\n", e.count, e.x, e.y, bit(e.turned), item::def(e.item).name));
                    }
                }
            }
            for b in v.craft.blueprints.iter() {
                s.push_str(&format!("plan {} {} {} {} {} {} {} {} {}\n", b.recipe, b.x, b.y, b.z, b.yaw, b.filled[0], b.filled[1], b.filled[2], b.progress));
            }
            let mut n = 0;
            for g in v.loot.ground.iter() {
                if n < MOST_LYING && w.is_kept(g.x, g.y) {
                    s.push_str(&format!("lies {} {} {} {} {}\n", g.stack.count, g.x, g.y, g.z, item::def(g.stack.item).name));
                    for e in g.cargo.iter() {
                        s.push_str(&format!("in {} {} {} {} {}\n", e.count, e.x, e.y, bit(e.turned), item::def(e.item).name));
                    }
                    n += 1;
                }
            }
            for h in v.blasts.hulls.iter() {
                if w.is_kept(h.x, h.y) {
                    s.push_str(&format!("hull {} {} {} {} {} {} {} {}\n", h.x, h.y, h.z, h.ux, h.uy, h.hu, h.hv, h.high));
                }
            }
        }
        s
    }

    // Puts the text's things into the world, which is as it was made. How many things the player built came of it; none if it is another
    // world's. A line that makes no sense is passed over.
    pub fn take_kept(&mut self, text: &str) -> usize {
        let mut blocks: Vec<Built> = Vec::new();
        let mut frames: Vec<Plan> = Vec::new();
        let mut broken: Vec<Built> = Vec::new();
        let mut doors: Vec<DoorRecord> = Vec::new();
        let mut walls: Vec<WallHole> = Vec::new();
        let mut roofs: Vec<RoofHole> = Vec::new();
        let mut pieces: Vec<Wreck> = Vec::new();
        let mut felled: Vec<edits::Removal> = Vec::new();
        let mut ruined: Vec<(f64, f64)> = Vec::new();
        let mut charred: Vec<(f64, f64, f64)> = Vec::new(); // of those, how much had burnt
        let (mut burnt, mut doused): (Vec<Burnt>, Vec<Burnt>) = (Vec::new(), Vec::new());
        let mut logs: Vec<Log> = Vec::new();
        let mut lying: Vec<Ground> = Vec::new();
        let mut forts: Vec<Fort> = Vec::new();
        let mut props: Vec<(CraftProp, Store)> = Vec::new();
        let mut plans: Vec<Blueprint> = Vec::new();
        let mut hulls: Vec<Hull> = Vec::new();
        let mut here = false;
        // what the last line was that something may be in, if it made sense
        let (mut open, mut stands) = (false, false);
        for line in text.lines() {
            if let Some(mark) = line.strip_prefix("world ") {
                here = mark.trim() == self.mark();
                continue;
            }
            if !here {
                continue;
            }
            let mut w = line.split_whitespace();
            let word = w.next().unwrap_or("");
            if word != "in" && word != "water" {
                open = false;
                stands = false;
            }
            match word {
                "block" => blocks.extend(block_of(&mut w)),
                "frame" => frames.extend(frame_of(&mut w)),
                "broken" => broken.extend(block_of(&mut w)),
                "door" => doors.extend(door_of(&mut w)),
                "wall" => walls.extend(wall_of(&mut w)),
                "roof" => roofs.extend(hole_of(&mut w)),
                "piece" => pieces.extend(piece_of(&mut w)),
                "fort" => forts.extend(fort_of(&mut w)),
                "prop" => {
                    if let Some(p) = prop_of(&mut w) {
                        props.push((p, survive_camp::store_for(&p)));
                        stands = true;
                    }
                }
                "water" => {
                    if let (true, Some(q), Some(n)) = (stands, props.last_mut(), number(&mut w)) {
                        if q.0.kind == craft::PROP_BARREL {
                            q.1.water = n.max(0.0).min(camp::BARREL_HOLDS);
                        }
                    }
                }
                "plan" => plans.extend(plan_of(&mut w)),
                "hull" => hulls.extend(hull_of(&mut w)),
                "felled" => felled.extend(felled_of(&mut w)),
                "log" => logs.extend(log_of(&mut w)),
                "blacklog" => logs.extend(log_of(&mut w).map(|mut l| {
                    l.burnt = true;
                    l
                })),
                "burnt" => burnt.extend(burnt_of(&mut w)),
                "doused" => doused.extend(burnt_of(&mut w)),
                "ruin" => {
                    if let Some(at) = number(&mut w).zip(number(&mut w)) {
                        ruined.push(at);
                        charred.extend(number(&mut w).filter(|b| *b > 0.0 && *b <= 1.0).map(|b| (at.0, at.1, b)));
                    }
                }
                "lies" => {
                    let g = lying_of(&mut w);
                    open = g.is_some();
                    lying.extend(g);
                }
                "in" => {
                    let e = packed_of(&mut w);
                    if let (true, Some(g), Some(e)) = (open, lying.last_mut(), e) {
                        pack_in(g, e);
                    }
                    if let (true, Some(q), Some(e)) = (stands, props.last_mut(), e) {
                        if q.0.kind == craft::PROP_CRATE {
                            pack_in(&mut q.1.g, e);
                        }
                    }
                }
                _ => {}
            }
        }
        let built = blocks.len() + frames.len() + forts.len() + props.len() + plans.len();
        if built == 0 {
            // (of a house that is gone altogether)
            if let Some(v) = self.survival.as_mut() {
                v.mend_again(&self.world.blocks, &broken);
            }
            return 0;
        }
        self.world.put_burnt(burnt, doused);
        self.world.put_kept(blocks, frames, doors, walls, roofs, pieces, forts);
        // (before what lies about, some of which lies on their rubble)
        self.world.raze_again(&ruined, (self.ch.x, self.ch.y));
        for r in self.world.ruins.list.iter_mut() {
            if let Some(c) = charred.iter().find(|c| c.0 == r.spec.lcx && c.1 == r.spec.lcy) {
                r.burnt = r.burnt.max(c.2);
            }
        }
        // a log without its `felled` line is dropped, and one whose tree the world does not take away
        logs.retain(|l| felled.iter().any(|r| r.kind == l.removal() && r.x == l.x && r.y == l.y));
        if felled.len() > 0 {
            self.world.fell_again(felled);
        }
        // (a tree that lies here already is left as it is)
        let there: Vec<(f64, f64)> = self.world.logs.list.iter().map(|q| (q.x, q.y)).collect();
        for l in logs {
            let down = self.world.cache.edits.removals.iter().any(|r| r.kind == l.removal() && r.x == l.x && r.y == l.y);
            let again = there.iter().any(|f| f.0 == l.x && f.1 == l.y) || self.world.logs.list.iter().any(|q| q.x == l.x && q.y == l.y && q.part == l.part);
            if down && !again {
                self.world.logs.add(l, self.ch.x, self.ch.y);
            }
        }
        if let Some(v) = self.survival.as_mut() {
            v.mend_again(&self.world.blocks, &broken);
            for g in lying {
                let _ = v.loot.lay(g.x, g.y, g.z, g.stack, g.cargo);
            }
            for (p, store) in props {
                let id = v.craft.put_prop(p);
                v.camp.put(id, store);
            }
            for b in plans {
                v.craft.put_blueprint(b);
            }
            for h in hulls {
                if !v.blasts.hulls.iter().any(|q| q.x == h.x && q.y == h.y) {
                    v.blasts.hulls.push(h);
                }
            }
        }
        built
    }
}
