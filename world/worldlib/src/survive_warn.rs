// survive_warn - whoever is in a house of one's own is told when what holds up a floor or a roof of it is about to go: walls that zombies beat
// on, and walls that burn (docs/design/player-building.md). Only what nothing else holds up counts: as long as other walls hold a floor the
// screen says nothing. All walls in danger are taken together, as a fire has several of them at once. Of the player's own blows and shots
// nothing is said: who breaks his own walls has to know. Ours, not ZombieGame's.

use survival::building::SIDE;
use survival::framing::{self, FLOOR, ROOF};

use crate::blocks::Built;
use crate::cellways;
use crate::survive::Survival;
use crate::survive_blaze::What;
use crate::survive_raise::Grid;
use crate::world::World;

const BEATEN: f64 = 8.0; // seconds for which a wall counts as beaten on after a blow
const LOOKS: f64 = 0.5; // so often it is asked what would come down,
const AGAIN: f64 = 20.0; // and for so long nothing more is said
const UNDER: f64 = 4.0; // a floor that is no more than this over the feet is the one that is stood on

pub struct Warn {
    beaten: Vec<([f64; 3], f64)>, // walls that zombies are at, and for how long they still count
    next: f64,
    quiet: f64,
}

impl Warn {
    pub fn new() -> Warn {
        Warn { beaten: Vec::new(), next: 0.0, quiet: 0.0 }
    }
}

fn kind_of(b: &Built) -> u8 {
    framing::kind_of(b.kind)
}

// The tiles of a house, in the frame of one of its pieces.
struct Footprint {
    g: Grid,
    lo: (i32, i32),
    hi: (i32, i32),
}

impl Footprint {
    fn of(world: &World, b: &Built) -> Footprint {
        let g = Grid::of(b);
        let (lo, hi, _top) = cellways::reaches(world, &g, b.top());
        Footprint { g: g, lo: lo, hi: hi }
    }

    fn has(&self, x: f64, y: f64) -> bool {
        let (u, v) = self.g.local(x, y);
        let edge = SIDE * 0.5 + 1.0;
        u > SIDE * (self.lo.0 as f64) - edge && u < SIDE * (self.hi.0 as f64) + edge && v > SIDE * (self.lo.1 as f64) - edge && v < SIDE * (self.hi.1 as f64) + edge
    }
}

fn words(kind: u8, under: bool, fire: bool) -> &'static str {
    match (kind, under, fire) {
        (FLOOR, true, false) => "They are breaking what holds up your floor",
        (FLOOR, true, true) => "What holds up your floor is burning",
        (ROOF, _, false) => "They are breaking what holds up the roof",
        (ROOF, _, true) => "What holds up the roof is burning",
        (_, _, false) => "They are breaking what holds up the floor above",
        (_, _, true) => "What holds up the floor above is burning",
    }
}

impl Survival {
    // A zombie has beaten on this piece.
    pub(crate) fn warn_beaten(&mut self, b: &Built) {
        if !b.framed() || !framing::upright(kind_of(b)) {
            return;
        }
        let at = [b.x, b.y, b.z];
        match self.raise.warn.beaten.iter().position(|w| w.0 == at) {
            Some(i) => self.raise.warn.beaten[i].1 = BEATEN,
            None => self.raise.warn.beaten.push((at, BEATEN)),
        }
    }

    // Each step.
    pub(crate) fn warn_step(&mut self, dt: f64, world: &World) {
        for w in self.raise.warn.beaten.iter_mut() {
            w.1 -= dt;
        }
        self.raise.warn.beaten.retain(|w| w.1 > 0.0);
        self.raise.warn.quiet = (self.raise.warn.quiet - dt).max(0.0);
        self.raise.warn.next -= dt;
        if self.raise.warn.next > 0.0 || self.raise.warn.quiet > 0.0 || self.dead || !world.blocks.framed {
            return;
        }
        self.raise.warn.next = LOOKS;
        if let Some(what) = self.warn_of(world) {
            self.fort_say(what);
            self.raise.warn.quiet = AGAIN;
        }
    }

    // What there is to say now.
    pub fn warn_of(&self, world: &World) -> Option<&'static str> {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let list = &world.blocks.list;
        // the walls in danger, and whether by fire
        let mut danger: Vec<(usize, bool)> = Vec::new();
        for p in self.blaze.parts.iter().filter(|p| p.alight() && matches!(p.what, What::Block { .. })) {
            danger.extend(world.blocks.at(p.at[0], p.at[1], p.at[2]).map(|i| (i, true)));
        }
        for w in self.raise.warn.beaten.iter() {
            danger.extend(world.blocks.at(w.0[0], w.0[1], w.0[2]).filter(|i| !danger.iter().any(|d| d.0 == *i)).map(|i| (i, false)));
        }
        danger.retain(|d| list[d.0].framed() && framing::upright(kind_of(&list[d.0])));
        if danger.is_empty() || (world.blocks.under_foot(px, py, pz).is_none() && !world.blocks.covered(px, py, pz + 30.0)) {
            return None;
        }
        // those of the house the player is in
        let home = danger.iter().map(|d| Footprint::of(world, &list[d.0])).find(|h| h.has(px, py))?;
        danger.retain(|d| home.has(list[d.0].x, list[d.0].y));
        let gone: Vec<usize> = danger.iter().map(|d| d.0).collect();
        let fire = danger.iter().any(|d| d.1);
        let mut best: Option<(u8, bool)> = None;
        let mut first = 9;
        for (i, b) in list.iter().enumerate() {
            if !b.framed() || gone.contains(&i) || !home.has(b.x, b.y) || world.borne_but(b, false, &gone) {
                continue;
            }
            let under = kind_of(b) == FLOOR && b.top() < pz + UNDER;
            // (one's own floor before the one above, and that before the roof)
            let rank = if under { 0 } else if kind_of(b) == ROOF { 2 } else { 1 };
            if rank < first {
                first = rank;
                best = Some((kind_of(b), under));
            }
        }
        best.map(|k| words(k.0, k.1, fire))
    }
}
