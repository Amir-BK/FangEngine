// survive_break - the player breaks what stands about: a blow that meets no zombie goes into the fence, tree, lamp or wall before it, and
// a bullet that a tree or a house's wall stops takes a little of that. Rules: survival::breaking; the walls: breakwall.rs; the pieces
// that fly: survive_debris.rs. Ours, not ZombieGame's.

use fang::math::{cos, sin};
use survival::bag::Stack;
use survival::breaking;
use survival::building;
use survival::framing;
use survival::door;
use survival::structure;
use survival::timber;
use survival::weapon;

use crate::breakwall::WallHit;
use crate::doors::DoorAt;
use crate::housewalk::to_world;
use crate::logs::Notch;
use crate::obstacle::{Obstacle, KIND_CAR, KIND_TRUNK};
use crate::survive::{Aim, EventKind, Survival, CHEST};
use crate::survive_harm::By;
use crate::world::World;
use crate::wreck::{made_of, PieceHit};

const ARM: f64 = 0.8; // of a weapon's reach at a zombie, which has a body to be reached at
const STEEP: f64 = 1.4; // no blow goes up or down more than this for each unit ahead
const LOW: f64 = -0.8; // how steeply a blow that would meet nothing goes down after all
const ASIDE: f64 = 0.17; // the cosine of how far from straight ahead (80 degrees) a blow goes for what is under the crosshair
// the cosine and sine of the ways a blow looks for a post beside straight ahead: 25 and 50 degrees, right and left
const SIDES: [(f64, f64); 4] = [(0.9063, -0.4226), (0.9063, 0.4226), (0.6428, -0.766), (0.6428, 0.766)];
const FRAY: f64 = 95.0; // with a zombie so near a blow is meant for that
const TOLD: f64 = 2.5; // seconds the screen says how much is left
const KEPT: usize = 60; // struck things remembered; the oldest is whole again after that

// A thing that was struck and still stands.
#[derive(Clone, Copy)]
pub(crate) struct Struck {
    x: f64,
    y: f64,
    kind: u8,
    left: f64, // of its strength, 1 to 0
    way: (f64, f64), // the way the first blow went,
    pub(crate) up: f64, // how far above the ground it met it,
    r: f64,    // and how thick the thing is there
}

pub struct Breaking {
    struck: Vec<Struck>,
    pub left: f64, // of what was struck last, 1 to 0,
    pub told: f64, // for how many seconds the screen still says so,
    pub what: u8,  // what it is made of (survival::breaking),
    pub named: &'static str, // what it is called,
    pub hard: bool, // and whether this weapon does it no harm
    pub low: bool, // what broke last left a hole that one cannot walk through
    pub at: Option<[f64; 3]>, // where it is, if it is zombies that beat it: the screen says which way that is
    pub broken: u32, // things and pieces of wall broken in this life
    pub scrapped: Vec<(f64, f64)>, // cars taken apart in this step: Game tells Cars, which has them
    pub shot: Vec<(f64, f64, f64, bool)>, // and those that shots have met: where, the damage, and whether they were the player's
    pub beaten: Vec<(Obstacle, f64, (f64, f64))>, // and that were struck by hand: the part of a whole one's strength, and the way of the blow
    pub(crate) by: Option<By>, // while something other than the player's own blow breaks (survive_harm.rs): the screen says nothing of it
    pub(crate) turn: usize,    // the log that is asked next whether what it leans on is still there (survive_timber.rs)
}

impl Breaking {
    pub fn new() -> Breaking {
        Breaking { struck: Vec::new(), left: 1.0, told: 0.0, what: breaking::PLANKS, named: "", hard: false, low: false, at: None, broken: 0, scrapped: Vec::new(), shot: Vec::new(), beaten: Vec::new(), by: None, turn: 0 }
    }
}

impl Survival {
    // The notches in the trees that have been struck and still stand.
    pub fn notches(&self) -> Vec<Notch> {
        let mut out = Vec::new();
        for s in self.breaking.struck.iter() {
            if s.kind == KIND_TRUNK {
                out.push(Notch { x: s.x, y: s.y, ux: s.way.0, uy: s.way.1, up: s.up, r: s.r, left: s.left });
            }
        }
        out
    }

    // A tree has been struck without a blow (the console's word `fell`).
    pub fn notch(&mut self, o: &Obstacle, way: (f64, f64), up: f64, left: f64) {
        self.breaking.struck.retain(|s| s.x != o.x || s.y != o.y || s.kind != o.kind);
        self.breaking.struck.push(Struck { x: o.x, y: o.y, kind: o.kind, left: left, way: way, up: up, r: o.hu });
    }

    pub fn break_step(&mut self, dt: f64) {
        self.breaking.told = (self.breaking.told - dt).max(0.0);
    }

    // A blow of weapon `w` that met nobody, by a figure that faces along the unit vector (fx, fy). It is for what is under the
    // crosshair if the arm gets there (the camera looks past the figure's shoulder), else for what is straight ahead, else for a post or
    // a trunk a little to the side. True if it met something.
    pub fn hack(&mut self, world: &mut World, aim: &Aim, fx: f64, fy: f64, w: u8) -> bool {
        let reach = weapon::def(w).reach * ARM;
        let flat = (aim.dir[0] * aim.dir[0] + aim.dir[1] * aim.dir[1]).sqrt().max(0.05);
        let slope = (aim.dir[2] / flat).max(-STEEP).min(STEEP);
        let (dx, dy) = (aim.target[0] - self.player.x, aim.target[1] - self.player.y);
        let far = (dx * dx + dy * dy).sqrt();
        // (not behind the figure's back)
        if far > 1.0 && far < reach && dx * fx + dy * fy > far * ASIDE {
            // a little farther than the point itself, which is on the face of what is meant
            if self.hack_at(world, (dx / far, dy / far), (far + 6.0).min(reach), slope, w, false, false) {
                return true;
            }
        }
        if self.hack_at(world, (fx, fy), reach, slope, w, false, false) {
            return true;
        }
        for k in 0..SIDES.len() {
            let (c, s) = SIDES[k];
            if self.hack_at(world, (fx * c - fy * s, fx * s + fy * c), reach, slope, w, true, false) {
                return true;
            }
        }
        // low furniture before the feet
        self.hack_at(world, (fx, fy), reach, slope.min(LOW), w, false, true)
    }

    // The same along one way. `posts`: only what stands on one foot; `low`: it goes lower than it was meant to, and the floor is not in its way.
    fn hack_at(&mut self, world: &mut World, way: (f64, f64), reach: f64, slope: f64, w: u8, posts: bool, low: bool) -> bool {
        let (fx, fy) = way;
        let a = [self.player.x, self.player.y, self.player.z + CHEST];
        let b = [a[0] + fx * reach, a[1] + fy * reach, a[2] + slope * reach];
        let wall = world.wall_met(a, b, true);
        let thing = world.thing_met(a, b, self.player.z, &mut self.scratch);
        let stop = world.sight_blocked(a, b, &mut self.scratch).unwrap_or(2.0);
        let tw = wall.map(|m| m.t).unwrap_or(2.0);
        let tt = thing.map(|m| m.0).unwrap_or(2.0);
        // a log that lies, if nothing is met before it
        if !posts && world.logs.any() {
            if let Some(m) = world.log_met(a, b, self.player.z, slope) {
                let mut first = tw.min(tt);
                if world.blocks.any() {
                    first = first.min(world.blocks.struck(a, b).0);
                }
                first = first.min(world.fort_met(a, b).map(|m| m.0).unwrap_or(2.0));
                first = first.min(world.door_met(a, b).map(|m| m.0).unwrap_or(2.0));
                first = first.min(world.furniture_met(a, b).map(|m| m.t).unwrap_or(2.0));
                if m.t <= first && stop > m.t - 0.08 {
                    let at = [a[0] + fx * reach * m.t, a[1] + fy * reach * m.t, a[2] + slope * reach * m.t];
                    self.chop_log(world, &m, w, at, way);
                    return true;
                }
            }
        }
        // something the player built
        if world.blocks.any() {
            let (t, i) = world.blocks.struck(a, b);
            let own = t <= 1.0 && world.blocks.list[i].framed();
            let floor = own && framing::kind_of(world.blocks.list[i].kind) == framing::FLOOR;
            if t <= 1.0 && t <= tw.min(tt) && stop > t - 0.08 && !(low && floor) {
                if posts {
                    return false;
                }
                let at = [a[0] + fx * reach * t, a[1] + fy * reach * t, a[2] + slope * reach * t];
                self.fight.mark(at, false);
                let d = building::def(world.blocks.list[i].kind);
                // (a blow that was meant for a zombie, and missed it, does one's own house no harm)
                let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
                if own && self.foes.list.iter().any(|z| z.alive() && (z.z - pz).abs() < FRAY && (z.x - px) * (z.x - px) + (z.y - py) * (z.y - py) < FRAY * FRAY) {
                    self.loud(breaking::KNOCK);
                    self.event(EventKind::Chop, at[0], at[1], at[2], d.stuff as f64);
                    return true;
                }
                let part = breaking::blow(w, d.stuff, d.size);
                self.loud(breaking::KNOCK);
                if part <= 0.0 {
                    self.event(EventKind::Chop, at[0], at[1], at[2], d.stuff as f64);
                    self.tell(d.stuff, 1.0, true);
                } else if !self.wear_block(world, i, part, true) {
                    self.debris.burst(at, (fx, fy), 2, 4.0, d.stuff);
                }
                return true;
            }
        }
        // boards over a window, or a patch
        if let Some((t, i)) = world.fort_met(a, b) {
            if t <= tw.min(tt) && stop > t - 0.08 {
                if posts {
                    return false;
                }
                let at = [a[0] + fx * reach * t, a[1] + fy * reach * t, a[2] + slope * reach * t];
                self.fight.mark(at, false);
                let f = world.doors.forts[i];
                let (stuff, size) = structure::face(f.kind, f.stage);
                let part = breaking::blow(w, stuff, size);
                self.loud(breaking::KNOCK);
                if part <= 0.0 {
                    self.event(EventKind::Chop, at[0], at[1], at[2], stuff as f64);
                    self.tell(stuff, 1.0, true);
                } else {
                    self.debris.burst(at, (fx, fy), 2, 4.0, stuff);
                    let _ = self.wear_fort(world, i, part * structure::strength(f.kind, f.stage), true);
                }
                return true;
            }
        }
        // a crate, a barrel or a bench of one's own
        if let Some((t, id)) = world.camp_met(a, b, self.player.z) {
            if t <= tw.min(tt) && stop > t - 0.08 {
                if posts {
                    return false;
                }
                self.camp_hack(world, id, w, [a[0] + fx * reach * t, a[1] + fy * reach * t, a[2] + slope * reach * t], (fx, fy));
                return true;
            }
        }
        // a door, or a piece of furniture
        let door = world.door_met(a, b);
        let piece = world.furniture_met(a, b);
        let td = door.map(|m| m.0).unwrap_or(2.0);
        let tp = piece.map(|m| m.t).unwrap_or(2.0);
        let t = td.min(tp);
        if t <= 1.0 && t <= tw.min(tt) && stop > t - 0.08 {
            if posts {
                return false;
            }
            let at = [a[0] + fx * reach * t, a[1] + fy * reach * t, a[2] + slope * reach * t];
            if tp <= td {
                if let Some(m) = piece {
                    return self.hit_piece(world, &m, w, at, (fx, fy));
                }
            } else if let Some((_t, d)) = door {
                self.hit_door(world, d, w, at, (fx, fy));
            }
            return true;
        }
        // a car or a rock before it takes the blow
        if tw.min(tt) > 1.0 || stop < tw.min(tt) - 0.08 {
            return false;
        }
        if posts && (tw <= tt || thing.map(|m| m.1.is_box()).unwrap_or(true)) {
            return false;
        }
        let t = tw.min(tt);
        let at = [a[0] + fx * reach * t, a[1] + fy * reach * t, a[2] + slope * reach * t];
        self.fight.mark(at, false);
        if tw <= tt {
            if let Some(m) = wall {
                let part = breaking::blow(w, m.stuff, 1.0);
                self.hit_wall(world, &m, part, at, (fx, fy), true);
            }
        } else if let Some((_t, o, stuff, size)) = thing {
            let part = breaking::blow(w, stuff, size);
            self.hit_thing(world, &o, stuff, size, part, [at[0], at[1], at[2].min(o.top)], (fx, fy), true);
        }
        true
    }

    // A bullet of weapon `w` that was stopped at `at` on its way along the unit vector `d`.
    pub fn chip(&mut self, world: &mut World, at: [f64; 3], d: [f64; 3], w: u8) {
        self.chip_by(world, at, d, weapon::def(w).damage);
    }

    // The same with the damage it does there (survive_rounds.rs).
    pub(crate) fn chip_by(&mut self, world: &mut World, at: [f64; 3], d: [f64; 3], damage: f64) {
        let a = [at[0] - d[0] * 3.0, at[1] - d[1] * 3.0, at[2] - d[2] * 3.0];
        let b = [at[0] + d[0] * 5.0, at[1] + d[1] * 5.0, at[2] + d[2] * 5.0];
        if self.chip_frame(world, a, b, damage) {
            return;
        }
        if let Some(m) = world.wall_met(a, b, false) {
            let part = breaking::worn(damage, m.stuff, 1.0);
            self.hit_wall(world, &m, part, at, (d[0], d[1]), false);
            return;
        }
        // (from farther off: a trunk is met a little before its bark, and nothing is met by who stands in it)
        let a = [at[0] - d[0] * 12.0, at[1] - d[1] * 12.0, at[2] - d[2] * 12.0];
        if let Some((_t, o, stuff, size)) = world.thing_met(a, b, at[2] - 20.0, &mut self.scratch) {
            if stuff == breaking::CAR {
                let mine = self.breaking.by.is_none();
                self.breaking.shot.push((o.x, o.y, damage, mine));
            }
            if stuff == breaking::TREE {
                let part = breaking::worn(damage, stuff, size);
                self.hit_thing(world, &o, stuff, size, part, at, (d[0], d[1]), false);
            }
        }
    }

    // The player's blow on a door. The bars hold it as they do against zombies.
    fn hit_door(&mut self, world: &mut World, d: DoorAt, w: u8, at: [f64; 3], way: (f64, f64)) {
        self.fight.mark(at, false);
        let part = breaking::blow(w, breaking::DOOR, 1.0);
        let (x, y, z) = world.door_place(d);
        self.event(EventKind::DoorHit, x, y, z, 1.0);
        self.loud(door::THUD);
        if part <= 0.0 || !world.door_breaks(d) {
            self.tell(breaking::DOOR, 1.0, true);
            return;
        }
        let (_left, whole) = world.door_holds(d);
        let broken = match world.beam_at(d) {
            Some(n) => {
                world.shake_door(d);
                let _ = self.wear_fort(world, n, world.doors.full * part, false);
                false
            }
            None => world.hack_door(d, part),
        };
        self.tell(breaking::DOOR, (world.door_holds(d).0 / whole).max(0.0).min(1.0), false);
        if !broken {
            self.debris.burst(at, way, 2, 4.0, breaking::DOOR);
            return;
        }
        self.door_gave(world, d, way);
    }

    // The door is broken: the same of it.
    fn door_gave(&mut self, world: &mut World, d: DoorAt, way: (f64, f64)) {
        let (x, y, z) = world.door_place(d);
        self.debris.burst([x, y, z + 32.0], way, 9, 16.0, breaking::DOOR);
        self.breaking.broken += 1;
        // (what burns through a door is not heard: it is the fire that is)
        if self.breaking.by != Some(By::Fire) {
            self.event(EventKind::DoorBroken, x, y, z, 0.0);
            self.loud(breaking::CRASH);
        }
        self.forts_fall(world);
        self.leave(world, breaking::DOOR, 1.0, x - way.0 * 24.0, y - way.1 * 24.0, z);
    }

    // Something else runs into a door (survive_harm.rs): `part` of its strength is taken off it, its bar first.
    pub(crate) fn wear_door(&mut self, world: &mut World, d: DoorAt, part: f64, way: (f64, f64)) -> bool {
        let (x, y, z) = world.door_place(d);
        if self.breaking.by != Some(By::Fire) {
            self.event(EventKind::DoorHit, x, y, z, 1.0);
        }
        if !world.door_breaks(d) {
            return false;
        }
        if let Some(n) = world.beam_at(d) {
            world.shake_door(d);
            let _ = self.wear_fort(world, n, world.doors.full * part, false);
            if part < 1.0 {
                return false;
            }
        }
        if !world.hack_door(d, part) {
            self.debris.burst([x, y, z + 32.0], way, 2, 4.0, breaking::DOOR);
            return false;
        }
        self.door_gave(world, d, way);
        true
    }

    // And into a piece of furniture.
    pub(crate) fn wear_piece(&mut self, world: &mut World, m: &PieceHit, part: f64, way: (f64, f64)) -> bool {
        let (_named, stuff, size) = match made_of(m.piece.kind) {
            Some(q) => q,
            None => return false,
        };
        let at = {
            let h = &world.slots[m.slot].open[m.house];
            let (x, y) = to_world(&h.spec, h.a0 + m.piece.x, h.f0 + m.piece.y);
            [x, y, h.floor_z(m.piece.floor) + m.piece.base + (m.piece.height * 0.6).min(40.0)]
        };
        if self.breaking.by != Some(By::Fire) {
            self.event(EventKind::Chop, at[0], at[1], at[2], stuff as f64);
        }
        if world.hurt_piece(m, part.min(1.0)) > 0.0 {
            self.debris.burst(at, way, 2, 4.0, stuff);
            return false;
        }
        self.piece_falls(world, m, stuff, size, way, true);
        true
    }

    // The player's blow on a piece of furniture. False if it is one that nothing happens to.
    fn hit_piece(&mut self, world: &mut World, m: &PieceHit, w: u8, at: [f64; 3], way: (f64, f64)) -> bool {
        let (named, stuff, size) = match made_of(m.piece.kind) {
            Some(q) => q,
            None => return false,
        };
        self.fight.mark(at, false);
        self.event(EventKind::Chop, at[0], at[1], at[2], stuff as f64);
        self.loud(breaking::KNOCK);
        let part = breaking::blow(w, stuff, size);
        if part <= 0.0 {
            self.tell(stuff, 1.0, true);
            self.breaking.named = named;
            return true;
        }
        let left = world.hurt_piece(m, part);
        self.tell(stuff, left, false);
        self.breaking.named = named;
        if left > 0.0 {
            self.debris.burst(at, way, 2, 4.0, stuff);
            return true;
        }
        self.piece_falls(world, m, stuff, size, way, true);
        true
    }

    // A piece of furniture falls apart: what was in it lies about, and what can be used of it. `mine`: it is the player's doing.
    pub(crate) fn piece_falls(&mut self, world: &mut World, m: &PieceHit, stuff: u8, size: f64, way: (f64, f64), mine: bool) {
        let (spec, floor, x, y) = {
            let h = &world.slots[m.slot].open[m.house];
            let (x, y) = to_world(&h.spec, h.a0 + m.piece.x, h.f0 + m.piece.y);
            (h.spec, h.floor_z(m.piece.floor), x, y)
        };
        self.debris.burst([x, y, floor + m.piece.base + (m.piece.height * 0.6).min(40.0)], way, 8, m.piece.hx.max(m.piece.hy), stuff);
        let burns = self.breaking.by == Some(By::Fire);
        if burns {
            self.spill_burnt(&spec, &world.plans[m.plan].pieces, m.n, floor);
        } else {
            self.spill(&spec, &world.plans[m.plan].pieces, m.n, floor);
        }
        if burns {
            self.breaking.broken += 1;
        } else if mine {
            self.gone(stuff, 1.0, [x, y, floor]);
        } else {
            self.event(EventKind::Breaks, x, y, floor, stuff as f64);
            self.foes.noise(x, y, floor, breaking::CRASH);
        }
        self.leave(world, stuff, size, x, y, floor);
        self.foes.forget_ways();
    }

    pub(crate) fn tell(&mut self, stuff: u8, left: f64, hard: bool) {
        if self.breaking.by.is_some() {
            return;
        }
        self.breaking.what = stuff;
        self.breaking.named = breaking::name(stuff);
        self.breaking.left = left;
        self.breaking.told = TOLD;
        self.breaking.hard = hard;
        self.breaking.low = false;
        self.breaking.at = None;
    }

    // `blow`: by hand, which is heard as a blow; a bullet is heard as a shot.
    pub(crate) fn hit_wall(&mut self, world: &mut World, m: &WallHit, part: f64, at: [f64; 3], way: (f64, f64), blow: bool) {
        if world.wall_gone(m) {
            return; // (another pellet of the shot that broke it)
        }
        if blow {
            self.event(EventKind::Chop, at[0], at[1], at[2], m.stuff as f64);
            self.loud(breaking::KNOCK);
        }
        if part <= 0.0 {
            self.tell(m.stuff, 1.0, true);
            return;
        }
        let left = world.hurt_wall(m, part);
        self.tell(m.stuff, left, false);
        if left > 0.0 {
            self.debris.burst(at, way, 2, 4.0, m.stuff);
            return;
        }
        self.wall_gave(world, m, way);
    }

    // The piece of wall that was met is a hole by now: its pieces fly, what was in it lies about, and whatever hung on it falls.
    pub(crate) fn wall_gave(&mut self, world: &mut World, m: &WallHit, way: (f64, f64)) {
        let h = &world.slots[m.slot].open[m.house];
        let mid = (m.cut.lo + m.cut.hi) * 0.5;
        let across = (m.cut.t0 + m.cut.t1) * 0.5;
        let (x, y) = if m.cut.along_i { to_world(&h.spec, mid, across) } else { to_world(&h.spec, across, mid) };
        let floor = h.floor_z(m.cut.floor);
        // (what holds the house up: it is asked how it stands when all blows of the step have landed)
        if m.cut.floor == 0 && m.cut.side >= 0 && m.stuff != breaking::WINDOW {
            self.collapse.lost(h.spec.lcx, h.spec.lcy);
        }
        self.debris.burst([x, y, (m.cut.z0 + m.cut.z1) * 0.5], way, 9, (m.cut.hi - m.cut.lo) * 0.5, m.stuff);
        self.gone(m.stuff, 1.0, [x, y, floor]);
        if self.breaking.by.is_none() {
            self.breaking.low = !world.way_through(m.slot, m.house, &m.cut);
        }
        // on the side of the wall the player is on: nobody has to climb after it
        self.leave(world, m.stuff, 1.0, x - way.0 * 24.0, y - way.1 * 24.0, floor);
        self.forts_fall(world);
        self.foes.forget_ways();
    }

    fn hit_thing(&mut self, world: &mut World, o: &Obstacle, stuff: u8, size: f64, part: f64, at: [f64; 3], way: (f64, f64), blow: bool) {
        if blow {
            self.event(EventKind::Chop, at[0], at[1], at[2], stuff as f64);
            self.loud(breaking::KNOCK);
        }
        if part <= 0.0 {
            self.tell(stuff, 1.0, true);
            return;
        }
        // (a car has one condition, whatever harms it: Cars has it. A burnt shell has none left, and is taken apart like any other thing)
        if stuff == breaking::CAR && o.size >= 1.0 {
            self.debris.burst(at, way, 2, 4.0, stuff);
            self.breaking.beaten.push((*o, part, way));
            return;
        }
        let (left, up) = self.wear_thing(world, o, stuff, part, at, way);
        if left > 0.0 {
            // the last warning
            if blow && stuff == breaking::TREE && left < timber::CREAKS {
                let ground = world.footing(o.x, o.y);
                let high = o.crown_top.max(o.top) - ground - up;
                self.event(EventKind::TreeCreaks, o.x, o.y, ground, high.max(40.0));
            }
            return;
        }
        if stuff == breaking::TREE {
            if self.fells(world, o, way, up) && !blow && self.breaking.by.is_none() {
                self.loud(breaking::KNOCK);
            }
            return;
        }
        let one = [(*o, stuff, size)].to_vec();
        let _ = self.things_give(world, &one, way);
    }

    // Takes `part` of the strength of a thing of the world. What is left of it (at 0 it is forgotten, and has to give way now), and how far
    // above the ground it was met first.
    pub(crate) fn wear_thing(&mut self, world: &World, o: &Obstacle, stuff: u8, part: f64, at: [f64; 3], way: (f64, f64)) -> (f64, f64) {
        let mut n = self.breaking.struck.len();
        for i in 0..self.breaking.struck.len() {
            let s = self.breaking.struck[i];
            if s.x == o.x && s.y == o.y && s.kind == o.kind {
                n = i;
            }
        }
        if n == self.breaking.struck.len() {
            if n >= KEPT {
                self.breaking.struck.remove(0);
                n -= 1;
            }
            let up = (at[2] - world.footing(o.x, o.y)).max(timber::STUMP.0).min(timber::STUMP.1);
            self.breaking.struck.push(Struck { x: o.x, y: o.y, kind: o.kind, left: 1.0, way: way, up: up, r: o.hu });
        }
        let left = self.breaking.struck[n].left - part;
        let up = self.breaking.struck[n].up;
        self.breaking.struck[n].left = left;
        self.tell(stuff, left.max(0.0), false);
        if left > 1.0e-6 {
            self.debris.burst(at, way, 2, 4.0, stuff);
            return (left, up);
        }
        self.tell(stuff, 0.0, false);
        self.breaking.struck.remove(n);
        (0.0, up)
    }

    // A tree is cut through `up` above the ground and falls the way of the last blow (logs.rs); survive_timber.rs does the rest.
    pub(crate) fn fells(&mut self, world: &mut World, o: &Obstacle, way: (f64, f64), up: f64) -> bool {
        let long = (way.0 * way.0 + way.1 * way.1).sqrt();
        let way = if long > 1.0e-6 { (way.0 / long, way.1 / long) } else { (1.0, 0.0) };
        if !world.fell_tree(o, way, up, (self.player.x, self.player.y)) {
            return false; // (as many edits as a world takes: it stands)
        }
        self.breaking.broken += 1;
        true
    }

    // Things of the street that are used up give way, all in one change of the world.
    pub(crate) fn things_give(&mut self, world: &mut World, list: &Vec<(Obstacle, u8, f64)>, way: (f64, f64)) -> bool {
        let mut at: Vec<(f64, f64, u8)> = Vec::new();
        for (o, stuff, _size) in list.iter() {
            if o.kind == KIND_CAR {
                self.breaking.scrapped.push((o.x, o.y));
            } else if *stuff != breaking::LAMP {
                at.push((o.x, o.y, o.kind));
            }
        }
        for (o, _stuff, _size) in list.iter() {
            world.thrown(o, way.0, way.1);
        }
        if !at.is_empty() && !world.break_things(&at) {
            return false; // (as many edits as a world takes: they stay)
        }
        for (o, stuff, size) in list.iter() {
            // a street lamp falls as a tree does, and lies there (logs.rs)
            if *stuff == breaking::LAMP {
                if self.fells(world, o, way, timber::STUMP.0) {
                    self.event(EventKind::Breaks, o.x, o.y, world.footing(o.x, o.y), *stuff as f64);
                }
                continue;
            }
            let ground = self.debris.topples(world, o, *stuff, way, 0.0, None);
            self.gone(*stuff, *size, [o.x, o.y, ground]);
            // (a car's box says whether it is a burnt shell, which gives less: cars.rs)
            let worth = if o.kind == KIND_CAR { o.size } else { *size };
            self.leave(world, *stuff, worth, o.x - way.0 * 8.0, o.y - way.1 * 8.0, ground);
        }
        true
    }

    pub(crate) fn gone(&mut self, stuff: u8, size: f64, at: [f64; 3]) {
        self.breaking.broken += 1;
        if self.breaking.by == Some(By::Fire) && stuff != breaking::WINDOW {
            return; // (it is the fire that is heard)
        }
        self.event(EventKind::Breaks, at[0], at[1], at[2], stuff as f64);
        let far = breaking::CRASH * size.max(1.0);
        match self.breaking.by {
            None => self.crash(far, at),
            Some(By::Tree) => {} // (the tree's own crash is heard)
            Some(_) => self.foes.noise(at[0], at[1], at[2], far),
        }
    }

    // The noise of something that comes down, heard `far` off.
    pub(crate) fn crash(&mut self, far: f64, at: [f64; 3]) {
        let (dx, dy) = (at[0] - self.player.x, at[1] - self.player.y);
        if dx * dx + dy * dy < 100.0 * 100.0 {
            self.loud(far); // (the player's own doing: the screen says how far it is heard)
        } else {
            self.foes.noise(at[0], at[1], at[2], far);
        }
    }

    // What can be picked up of it. `z`: about the height it lies at.
    pub(crate) fn leave(&mut self, world: &World, stuff: u8, size: f64, x: f64, y: f64, z: f64) {
        if self.breaking.by == Some(By::Fire) {
            return;
        }
        let list = breaking::remains(stuff, size);
        for k in 0..list.len() {
            let (id, count) = list[k];
            if count > 0 {
                let turn = (self.breaking.broken as f32) * 2.4 + (k as f32) * 3.0;
                let (px, py) = (x + (cos(turn) as f64) * 7.0, y + (sin(turn) as f64) * 7.0);
                let lies = world.stand(px, py, z);
                self.drop_stack(Stack { item: id, count: count }, px, py, lies);
            }
        }
    }
}
