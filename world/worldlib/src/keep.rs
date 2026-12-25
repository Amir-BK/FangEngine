// keep - what stays of the world round what the player has built. A new life has whole houses, shut doors and nothing built; but within
// ROUND of a block all is left as it was: the blocks, the walls, doors and furniture of the houses there, what was felled, and what lies
// on the ground. The same as text is what a host writes to a file, so that it is there when the game is started again (worldvk's
// basefile.rs). With nothing built there is nothing to keep, and every world is as it was without this.
//
// The text, one thing a line, every number written so that it is read as the same one:
//   world NAME SWITCHES                                     which world it is of: in another one nothing of it is taken
//   block KIND X Y UX UY Z FOOT TURN OVER LEFT
//   door LOTX LOTY N FRONT OPEN HP BARRED MENDS
//   wall LOTX LOTY FLOOR DOOR FRONT ALONG LO HI T0 T1 Z0 Z1 SIDE LEFT
//   piece LOTX LOTY KIND FLOOR X Y LEFT
//   felled KIND X Y R
//   lies COUNT X Y Z NAME
//   in COUNT X Y TURNED NAME                                a thing in the garment of the `lies` line before it, and its cell there

use std::str::SplitWhitespace;

use survival::bag::{self, Entry, Stack, INSIDE};
use survival::building;
use survival::item;
use worldgen::edits;

use crate::blocks::Built;
use crate::breakwall::WallHole;
use crate::doors::DoorRecord;
use crate::game::Game;
use crate::housewalk::Cut;
use crate::survive_loot::Ground;
use crate::world::World;
use crate::wreck::Wreck;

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
    let b = Built {
        kind: whole(w, (building::KINDS - 1) as f64)? as u8,
        x: number(w)?,
        y: number(w)?,
        ux: number(w)?,
        uy: number(w)?,
        z: number(w)?,
        foot: number(w)?,
        turn: whole(w, 3.0)? as u8,
        over: flag(w)?,
        left: number(w)?,
        hid: 0,
    };
    if (b.ux * b.ux + b.uy * b.uy - 1.0).abs() < 1.0e-3 && b.left > 0.0 && b.left <= 1.0 { Some(b) } else { None }
}

fn door_of(w: &mut SplitWhitespace) -> Option<DoorRecord> {
    Some(DoorRecord { lot_x: number(w)?, lot_y: number(w)?, n: whole(w, 1000.0)? as usize, front: flag(w)?, open: flag(w)?, hp: number(w)?, barred: flag(w)?, mends: whole(w, 255.0)? as u8 })
}

fn wall_of(w: &mut SplitWhitespace) -> Option<WallHole> {
    let (lot_x, lot_y) = (number(w)?, number(w)?);
    let cut = Cut { floor: whole(w, 100.0)? as usize, door: flag(w)?, front: flag(w)?, along_i: flag(w)?, lo: number(w)?, hi: number(w)?, t0: number(w)?, t1: number(w)?, z0: number(w)?, z1: number(w)?, side: number(w)? as i32 };
    if cut.side < -1 || cut.side > 3 {
        return None;
    }
    Some(WallHole { lot_x: lot_x, lot_y: lot_y, cut: cut, left: number(w)? })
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

impl World {
    // Is (x, y) near enough to something built that it stays as it is?
    pub fn is_kept(&self, x: f64, y: f64) -> bool {
        self.blocks.list.iter().any(|b| (b.x - x) * (b.x - x) + (b.y - y) * (b.y - y) < ROUND * ROUND)
    }

    // Which world this is, as a word and its switches: things kept in one do not belong in another.
    pub fn mark(&self) -> String {
        let mut s = String::new();
        for i in 0..self.seed.len {
            s.push(self.seed.name[i] as char);
        }
        s.push_str(&format!(" {} {} {} {} {} {} {}", bit(self.organic), bit(self.grown), self.island, bit(self.relief), bit(self.rivers), bit(self.sea), bit(self.roads)));
        s
    }

    // A new life: all is whole and shut again, but for what is round something built.
    pub fn renew(&mut self) {
        if !self.blocks.any() {
            self.reset_doors();
            return;
        }
        let blocks = self.blocks.list.clone();
        let mut doors = self.doors.list.clone();
        let mut walls = self.doors.holes.clone();
        let mut pieces = self.doors.wrecks.clone();
        doors.retain(|r| self.is_kept(r.lot_x, r.lot_y));
        walls.retain(|r| self.is_kept(r.lot_x, r.lot_y));
        pieces.retain(|r| self.is_kept(r.lot_x, r.lot_y));
        self.reset_doors();
        self.put_kept(blocks, doors, walls, pieces);
    }

    // Puts what was kept into a world that has nothing of the kind.
    fn put_kept(&mut self, blocks: Vec<Built>, doors: Vec<DoorRecord>, walls: Vec<WallHole>, pieces: Vec<Wreck>) {
        for b in blocks {
            self.blocks.add(b);
        }
        // the houses there are made again with it
        let mut lots: Vec<(f64, f64)> = Vec::new();
        for r in doors.iter() {
            lots.push((r.lot_x, r.lot_y));
        }
        for r in walls.iter() {
            lots.push((r.lot_x, r.lot_y));
        }
        for r in pieces.iter() {
            lots.push((r.lot_x, r.lot_y));
            self.plan_again(r.lot_x, r.lot_y);
        }
        self.doors.list = doors;
        self.doors.holes = walls;
        self.doors.wrecks = pieces;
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
    // What is kept, as text; empty if nothing is built.
    pub fn kept(&self) -> String {
        let w = &self.world;
        let mut s = String::new();
        if !w.blocks.any() {
            return s;
        }
        s.push_str(&format!("world {}\n", w.mark()));
        for b in w.blocks.list.iter() {
            s.push_str(&format!("block {} {} {} {} {} {} {} {} {} {}\n", b.kind, b.x, b.y, b.ux, b.uy, b.z, b.foot, b.turn, bit(b.over), b.left));
        }
        for r in w.doors.list.iter() {
            if w.is_kept(r.lot_x, r.lot_y) {
                s.push_str(&format!("door {} {} {} {} {} {} {} {}\n", r.lot_x, r.lot_y, r.n, bit(r.front), bit(r.open), r.hp, bit(r.barred), r.mends));
            }
        }
        for r in w.doors.holes.iter() {
            if w.is_kept(r.lot_x, r.lot_y) {
                let c = &r.cut;
                s.push_str(&format!("wall {} {} {} {} {} {} {} {} {} {} {} {} {} {}\n", r.lot_x, r.lot_y, c.floor, bit(c.door), bit(c.front), bit(c.along_i), c.lo, c.hi, c.t0, c.t1, c.z0, c.z1, c.side, r.left));
            }
        }
        for r in w.doors.wrecks.iter() {
            if w.is_kept(r.lot_x, r.lot_y) {
                s.push_str(&format!("piece {} {} {} {} {} {} {}\n", r.lot_x, r.lot_y, r.kind, r.floor, r.x, r.y, r.left));
            }
        }
        // (those with a line are the edits file's own)
        for r in w.cache.edits.removals.iter() {
            if r.line == 0 && r.kind <= edits::HEDGE && w.is_kept(r.x, r.y) {
                s.push_str(&format!("felled {} {} {} {}\n", r.kind, r.x, r.y, r.r));
            }
        }
        if let Some(v) = &self.survival {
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
        }
        s
    }

    // Puts the text's things into the world, which is as it was made. How many blocks came of it; none if it is another world's. A line
    // that makes no sense is passed over.
    pub fn take_kept(&mut self, text: &str) -> usize {
        let mut blocks: Vec<Built> = Vec::new();
        let mut doors: Vec<DoorRecord> = Vec::new();
        let mut walls: Vec<WallHole> = Vec::new();
        let mut pieces: Vec<Wreck> = Vec::new();
        let mut felled: Vec<edits::Removal> = Vec::new();
        let mut lying: Vec<Ground> = Vec::new();
        let mut here = false;
        let mut open = false; // the last `lies` line made sense: what is in it may follow
        for line in text.lines() {
            if let Some(mark) = line.strip_prefix("world ") {
                here = mark.trim() == self.world.mark();
                continue;
            }
            if !here {
                continue;
            }
            let mut w = line.split_whitespace();
            match w.next().unwrap_or("") {
                "block" => blocks.extend(block_of(&mut w)),
                "door" => doors.extend(door_of(&mut w)),
                "wall" => walls.extend(wall_of(&mut w)),
                "piece" => pieces.extend(piece_of(&mut w)),
                "felled" => felled.extend(felled_of(&mut w)),
                "lies" => {
                    let g = lying_of(&mut w);
                    open = g.is_some();
                    lying.extend(g);
                }
                "in" => {
                    if let (true, Some(g), Some(e)) = (open, lying.last_mut(), packed_of(&mut w)) {
                        pack_in(g, e);
                    }
                }
                _ => {}
            }
        }
        if blocks.len() == 0 {
            return 0;
        }
        self.world.put_kept(blocks, doors, walls, pieces);
        if felled.len() > 0 {
            self.world.fell_again(felled);
        }
        if let Some(v) = self.survival.as_mut() {
            for g in lying {
                let _ = v.loot.lay(g.x, g.y, g.z, g.stack, g.cargo);
            }
        }
        self.world.blocks.list.len()
    }
}
