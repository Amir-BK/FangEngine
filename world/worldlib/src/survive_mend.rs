// survive_mend - mending a house of one's own where T is for the cubes (Voxel Build Mode, so in arcade; docs/design/player-building.md): what
// has been broken off it is remembered, and T at such a piece, or at the hole it left, plans the next stage of it as it was. T anywhere else
// takes the hands to the cubes as ever. What is planned, brought and hammered is survive_raise.rs's. It is kept with the base, for the next
// life and for when the game is started again (keep.rs); without it T still goes on with what has begun: studs without planks, a doorway
// without its door. Ours, not ZombieGame's.

use fang::math::{cos, sin};
use survival::framing::{self, DOORWAY, HUNG, PLATED, ROOF, WALL, WINDOW};

use crate::blocks::{Blocks, Built};
use crate::digest::Mix;
use crate::storeys;
use crate::survive::{Aim, Survival};
use crate::survive_raise::gap;
use crate::world::World;

const MOST: usize = 240; // so many pieces are remembered, the last ones
const FAR: f64 = 200.0; // farther than anything in reach
const OVERHEAD: f64 = 60.0; // what lies this high over the feet cannot be looked at from below: the view does not go up so far.
const LOOK_UP: (f64, f64) = (0.12, 0.29); // So whoever looks up this steeply means it, from there on up to as high as one can look,
const MEANS: (f64, f64) = (80.0, 10.0); // and so far ahead: the higher the look, the nearer (as in planning it, storeys.rs)

fn kind_of(b: &Built) -> u8 {
    framing::kind_of(b.kind)
}

fn stage_of(b: &Built) -> u8 {
    framing::stage_of(b.kind)
}

fn same_place(a: &Built, b: &Built) -> bool {
    (a.x - b.x).abs() < 1.0 && (a.y - b.y).abs() < 1.0 && (a.z - b.z).abs() < 1.0
}

// Is the one made of the other? A window with boards and one with a sheet of metal are the same wall.
fn same_kind(a: &Built, b: &Built) -> bool {
    let wall = |k: u8| if k == PLATED { WINDOW } else { k };
    wall(kind_of(a)) == wall(kind_of(b))
}

// (nothing where nothing was broken)
pub fn mix(lost: &Vec<Built>, m: &mut Mix) {
    for b in lost.iter() {
        m.int(b.kind as i64);
        m.long(b.x);
        m.long(b.y);
        m.long(b.z);
    }
}

impl Survival {
    // Stages of this piece have just been broken; `b`: as it was before, `stays`: how many are left.
    pub(crate) fn mend_note(&mut self, b: &Built, stays: u8) {
        // (a door's bars are not built)
        let count = if kind_of(b) == DOORWAY { stage_of(b).min(HUNG) } else { stage_of(b) };
        if stays >= count {
            return;
        }
        let mut was = *b;
        was.kind = framing::code(kind_of(b), count);
        if let Some(i) = self.raise.lost.iter().position(|o| same_place(o, b)) {
            if same_kind(&self.raise.lost[i], b) && stage_of(&self.raise.lost[i]) >= count {
                return;
            }
            let _ = self.raise.lost.remove(i);
        }
        if self.raise.lost.len() >= MOST {
            let _ = self.raise.lost.remove(0);
        }
        self.raise.lost.push(was);
    }

    // This stands there now: is it as it was?
    pub(crate) fn mend_done(&mut self, b: &Built) {
        self.raise.lost.retain(|o| !same_place(o, b) || (same_kind(o, b) && stage_of(b) < stage_of(o)));
    }

    // It was taken down by hand: that is no harm to mend.
    pub(crate) fn mend_forget(&mut self, b: &Built) {
        self.raise.lost.retain(|o| !same_place(o, b));
    }

    // What was broken before, in another life or an earlier game, in a world whose pieces stand again. What makes no sense is passed over.
    pub(crate) fn mend_again(&mut self, blocks: &Blocks, broken: &Vec<Built>) {
        for b in broken.iter() {
            // (asked first: the number of a cube has no kind)
            if !b.framed() {
                continue;
            }
            let (kind, count) = (kind_of(b), stage_of(b));
            if count == 0 || count > if kind == DOORWAY { HUNG } else { framing::stages(kind) } {
                continue;
            }
            self.mend_note(b, 0);
            if let Some(i) = blocks.at(b.x, b.y, b.z) {
                let stands = blocks.list[i];
                if stands.framed() {
                    self.mend_done(&stands);
                }
            }
        }
    }

    // What T would begin at this place, which nothing stands at any more; None: something is in the way, or it is planned.
    fn mend_begins(world: &World, o: &Built) -> Option<Built> {
        // (stairs are planned whole, from the lower half)
        let mut b = if o.flight() && storeys::upper(o) { storeys::other_half(o) } else { *o };
        let free = |b: &Built| !world.blocks.taken(b) && world.blocks.plan_at(b).is_none();
        if !free(&b) || (b.flight() && !free(&storeys::other_half(&b))) {
            return None;
        }
        b.kind = framing::code(if kind_of(&b) == PLATED { WINDOW } else { kind_of(&b) }, 1);
        b.over = Blocks::is_over(b.z, world.footing(b.x, b.y));
        b.left = 1.0;
        b.hid = 0;
        if !b.flight() {
            b.turn = 0;
        }
        Some(b)
    }

    // What T is for, once it is known what E is for: the nearest of all that is looked at, if that is a hole, a plan, or a piece that lacks
    // something, from as far off as cubes are put (to plan costs nothing; to build it one steps closer). 'met': how far along the look it is.
    pub(crate) fn mend_seek(&mut self, world: &World, aim: &Aim, met: &dyn Fn(&Built) -> Option<f64>) {
        self.raise.hole = None;
        self.raise.lacks = None;
        self.raise.drops = None;
        if !self.mode.voxel_build || self.building.on || self.raise.first {
            return;
        }
        let (px, py) = (self.player.x, self.player.y);
        let about = |b: &Built| (b.x - px).abs() < FAR && (b.y - py).abs() < FAR;
        let mut best = 9.0;
        let mut piece = None;
        for b in world.blocks.list.iter().filter(|b| about(b)) {
            if let Some(t) = met(b).filter(|t| *t < best) {
                best = t;
                piece = Some(*b);
            }
        }
        let mut hole = None;
        for o in self.raise.lost.iter().filter(|o| about(o)) {
            if let Some(t) = met(o).filter(|t| *t < best) {
                if let Some(b) = Survival::mend_begins(world, o) {
                    best = t;
                    hole = Some(b);
                }
            }
        }
        for p in world.blocks.plans.iter().filter(|p| about(&p.b)) {
            // (one on a piece is where that is)
            if let Some(t) = met(&p.b).filter(|t| *t < best + 1.0e-6) {
                best = t;
                self.raise.drops = Some(*p);
            }
        }
        if self.raise.drops.is_some() {
            return;
        }
        self.raise.hole = hole;
        if hole.is_none() {
            self.raise.lacks = piece.filter(|b| b.framed() && self.mend_kind(b).is_some());
        }
        if hole.is_none() && self.raise.lacks.is_none() {
            self.mend_over(world, aim);
        }
    }

    // Where nothing else is there for T and one looks up: the tile or panel overhead that lacks something, or the plan for it.
    fn mend_over(&mut self, world: &World, aim: &Aim) {
        if aim.look[2] < LOOK_UP.0 {
            return;
        }
        let up = ((aim.look[2] - LOOK_UP.0) / (LOOK_UP.1 - LOOK_UP.0)).min(1.0);
        let far = MEANS.0 + (MEANS.1 - MEANS.0) * up;
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let at = (px - (sin(self.gaze) as f64) * far, py - (cos(self.gaze) as f64) * far);
        let mut best = 1.0e9;
        for o in self.raise.lost.clone().iter() {
            if !framing::covers(kind_of(o)) || o.z < pz + OVERHEAD || o.z > pz + framing::STOREY + 2.0 || gap(o, px, py) > framing::REACH {
                continue;
            }
            let off = (o.x - at.0) * (o.x - at.0) + (o.y - at.1) * (o.y - at.1);
            if off >= best {
                continue;
            }
            let plan = world.blocks.plan_at(o).map(|i| world.blocks.plans[i]);
            let stands = world.blocks.at(o.x, o.y, o.z).map(|i| world.blocks.list[i]).filter(|b| b.framed() && self.mend_kind(b).is_some());
            let hole = if plan.is_none() && stands.is_none() { Survival::mend_begins(world, o) } else { None };
            if plan.is_none() && stands.is_none() && hole.is_none() {
                continue;
            }
            best = off;
            self.raise.first = plan.is_some();
            if plan.is_some() {
                self.raise.plan = plan;
            }
            self.raise.hole = hole;
            self.raise.lacks = stands;
        }
    }

    // Which kind this piece is to go on as; None: it lacks nothing.
    fn mend_kind(&self, b: &Built) -> Option<u8> {
        let (kind, count) = (kind_of(b), stage_of(b));
        let was = self.raise.lost.iter().find(|o| same_place(o, b) && same_kind(o, b) && stage_of(o) > count);
        match was {
            Some(o) if kind == WINDOW && count == 1 => Some(kind_of(o)),
            Some(_o) => Some(kind),
            None if (kind == WALL || kind == DOORWAY) && count == 1 => Some(kind),
            None => None,
        }
    }

    // The piece that T would go on with, and as which kind.
    pub(crate) fn mend_piece(&self) -> Option<(Built, u8)> {
        let b = self.raise.lacks?;
        self.mend_kind(&b).map(|k| (b, k))
    }

    // Is T for one's own house here, though the mode has cubes?
    pub fn mends(&self) -> bool {
        self.mode.voxel_build && self.mode.blueprint_build && !self.building.on && (self.raise.first || self.raise.drops.is_some() || self.raise.hole.is_some() || self.mend_piece().is_some())
    }

    // What T would do at a hole.
    pub(crate) fn mend_words(b: &Built) -> &'static str {
        match kind_of(b) {
            framing::FLOOR => "put the floor back",
            framing::FLIGHT => "put the stairs back",
            ROOF => "put the roof back",
            DOORWAY => "put the doorway back",
            WINDOW => "put the window wall back",
            _ => "put the wall back",
        }
    }
}
