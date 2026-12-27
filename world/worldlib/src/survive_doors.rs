// survive_doors - the doors of the survival game: E opens and shuts the one in front of the player, and zombies that hunt somebody
// behind a shut one beat it down. Rules: survival::door; the doors themselves: doors.rs. A door does not shut on anybody.

use fang::math::{cos, sin};
use survival::door;
use survival::senses::Mind;

use crate::character::Character;
use crate::doors::{hole, DoorAt};
use crate::doorways::{self, stands_in, DoorUse, BODY};
use crate::housewalk::{to_local, to_world};
use crate::survive::{EventKind, Survival};
use crate::survive_foes::wall_radius;
use crate::world::World;

const TOLD: f64 = 500.0; // the screen tells of blows on a door this near
const BURST: f64 = 260.0; // when a door breaks, those who hunt somebody this near it
const SLIP_PACE: f64 = 190.0; // game units a second out of the doorway,
const SLIP_OUT: f64 = 34.0; // so far from the middle of the wall
const BURST_HUNT: f64 = 30.0; // still know for so many seconds where the player is

// A door being barred: which, where the player stood when it began, and for how long.
#[derive(Clone, Copy)]
pub struct Barring {
    pub at: DoorAt,
    pub x: f64,
    pub y: f64,
    pub done: f64,
}

// The player stands in the doorway and wants it shut: a step to (x, y) first, then it is, and barred if `bar`.
#[derive(Clone, Copy)]
pub struct Slip {
    pub at: DoorAt,
    pub x: f64,
    pub y: f64,
    pub left: f64, // seconds it may take
    pub bar: bool,
}

impl Survival {
    // The door E would work, if none of its score is better than `best` (less is better, as in survive_loot.rs).
    pub fn find_door(&mut self, world: &World, best: f64) -> Option<DoorUse> {
        let struck = if self.door_told > 0.0 { Some(self.door_at) } else { None };
        let mut found = self.seeker(struck).find(world, best, &mut self.scratch);
        if let Some(u) = found.as_mut() {
            u.own = u.open && self.in_door(world, u.at);
            u.occupied = u.own || (u.open && self.occupied(world, u.at));
        }
        found
    }

    // Who walks at a doorway a little beside its middle is led into it.
    pub fn door_guide(&mut self, world: &World, ch: &mut Character, dt: f64) {
        let from = self.guide_from;
        self.guide_from = (ch.x, ch.y);
        if !self.player.moving {
            return;
        }
        if let Some((x, y)) = doorways::guide(world, from, (ch.x, ch.y), ch.z, dt, &mut self.scratch) {
            ch.x = x;
            ch.y = y;
            self.guide_from = (x, y);
        }
    }

    // Does the player, a living zombie or an NPC (but the one whose step it is) stand in a doorway?
    fn in_door(&self, world: &World, at: DoorAt) -> bool {
        doorways::in_door(world, at, self.player.x, self.player.y, self.player.z, BODY - 1.0)
    }

    pub(crate) fn occupied(&self, world: &World, at: DoorAt) -> bool {
        let h = &world.slots[at.slot].open[at.house];
        let b = hole(&h.cuts[h.doors[at.n].cut]);
        if self.in_door(world, at) {
            return true;
        }
        for i in 0..self.foes.list.len() {
            let z = &self.foes.list[i];
            if !z.alive() {
                continue;
            }
            let (a, f) = to_local(&h.spec, z.x, z.y);
            if stands_in(&b, a, f, z.z, wall_radius(z.kind) - 1.0) {
                return true;
            }
        }
        self.npc_in(&b, &h.spec)
    }

    // E on a door.
    pub fn use_door(&mut self, world: &mut World, u: DoorUse) {
        if u.occupied {
            if u.own && !world.is_hatch(u.at) {
                self.begin_slip(world, u.at, false);
            }
            return;
        }
        let (x, y, z) = world.door_place(u.at);
        if !u.open && self.fort_lift(world, u.at) {
            return;
        }
        if u.barred {
            world.unbar_door(u.at, door::BARS);
            self.event(EventKind::Barred, x, y, z, 0.0);
            return;
        }
        world.set_door(u.at, !u.open);
        self.event(EventKind::Door, x, y, z, if u.open { 0.0 } else { 1.0 });
    }

    // Out of the doorway: into the house from an outer door if it is to be barred, else to the side one looks at.
    fn begin_slip(&mut self, world: &World, at: DoorAt, bar: bool) {
        let h = &world.slots[at.slot].open[at.house];
        let cut = &h.cuts[h.doors[at.n].cut];
        let b = hole(cut);
        let (ma, mf) = ((b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
        let (a, f) = to_local(&h.spec, self.player.x, self.player.y);
        let (gx, gy) = (self.player.x - (sin(self.gaze) as f64) * 10.0, self.player.y - (cos(self.gaze) as f64) * 10.0);
        let (ga, gf) = to_local(&h.spec, gx, gy);
        let outer = cut.side >= 0;
        let into = if cut.along_i { (h.f0 + h.f1) * 0.5 - mf } else { (h.a0 + h.a1) * 0.5 - ma };
        let looks = if cut.along_i { gf - f } else { ga - a };
        let way = if if outer && bar { into > 0.0 } else { looks > 0.0 } { SLIP_OUT } else { -SLIP_OUT };
        let free = |lo: f64, hi: f64, v: f64| v.max(lo + 8.0).min(hi - 8.0);
        let (x, y) = if cut.along_i { to_world(&h.spec, free(b.a0, b.a1, a), mf + way) } else { to_world(&h.spec, ma + way, free(b.f0, b.f1, f)) };
        self.slip = Some(Slip { at: at, x: x, y: y, left: 0.6, bar: bar });
    }

    // The step, and at its end the door.
    pub fn slip_step(&mut self, world: &mut World, ch: &mut Character, dt: f64) {
        let mut s = match self.slip {
            Some(s) => s,
            None => return,
        };
        let (dx, dy) = (s.x - ch.x, s.y - ch.y);
        let d = (dx * dx + dy * dy).sqrt();
        let step = (SLIP_PACE * dt).min(d);
        if d > 0.01 {
            ch.x += dx / d * step;
            ch.y += dy / d * step;
            world.push_houses(&mut ch.x, &mut ch.y, BODY, ch.z);
        }
        self.guide_from = (ch.x, ch.y);
        self.player.x = ch.x;
        self.player.y = ch.y;
        s.left -= dt;
        self.slip = Some(s);
        if d - step > 2.0 && s.left > 0.0 {
            return;
        }
        self.slip = None;
        if self.occupied(world, s.at) {
            return;
        }
        let (x, y, z) = world.door_place(s.at);
        world.set_door(s.at, false);
        self.event(EventKind::Door, x, y, z, 0.0);
        if s.bar && !world.door_barred(s.at) {
            self.barring = Some(Barring { at: s.at, x: ch.x, y: ch.y, done: 0.0 });
        }
    }

    // B at a shut door, and the seconds after it: barring takes a while of standing still, and a blow or a step ends it.
    pub fn bar_step(&mut self, world: &mut World, pressed: bool, dt: f64) {
        self.door_told = (self.door_told - dt).max(0.0);
        let struck = self.events.iter().any(|e| e.kind == EventKind::Hurt && (e.x != self.player.x || e.y != self.player.y));
        let here = match &self.door {
            Some(u) if (u.bare || u.worn) && u.ahead && !u.open && self.player.indoors && !struck && !self.ui_open() && self.loot.search.is_none() => Some(u.at),
            _ => None,
        };
        let (px, py) = (self.player.x, self.player.y);
        let here = match self.barring {
            Some(b) if !struck && !self.ui_open() && self.loot.search.is_none() && self.player.indoors && (px - b.x).abs() + (py - b.y).abs() < 6.0 => {
                let d = &world.slots[b.at.slot].open[b.at.house].doors[b.at.n];
                if d.open || d.hp <= 0.0 { None } else { Some(b.at) }
            }
            Some(_) => None,
            None => here,
        };
        // an open one is shut first, by the same key
        if pressed && self.bar_prompt() && !self.ui_open() && self.loot.search.is_none() {
            if let Some(u) = self.door {
                if u.open && (u.own || !self.player.indoors) {
                    self.begin_slip(world, u.at, true);
                    return;
                }
                if u.open {
                    self.use_door(world, u);
                    self.barring = Some(Barring { at: u.at, x: px, y: py, done: 0.0 });
                    return;
                }
            }
        }
        match (self.barring, here) {
            (Some(b), Some(at)) if b.at == at && (px - b.x).abs() + (py - b.y).abs() < 6.0 => {
                let done = b.done + dt;
                let (x, y, z) = world.door_place(at);
                if (done / 0.5).floor() > (b.done / 0.5).floor() {
                    // hammering is heard
                    self.foes.noise(x, y, z, door::THUD);
                    self.event(EventKind::Barred, x, y, z, 1.0);
                }
                if done >= door::BAR_SECONDS {
                    if world.door_barred(at) {
                        world.mend_door(at, door::MEND, door::BARS, door::MENDS);
                        self.event(EventKind::Barred, x, y, z, 3.0);
                    } else {
                        world.bar_door(at, door::BARS);
                        self.event(EventKind::Barred, x, y, z, 2.0);
                    }
                    // and how well it stands now
                    self.door_left = (world.door_hp(at).max(0.0) / (world.doors.full + door::BARS)).min(1.0);
                    self.door_told = 3.0;
                    self.door_at = (x, y, z);
                    self.barring = None;
                } else {
                    self.barring = Some(Barring { at: at, x: b.x, y: b.y, done: done });
                }
            }
            (None, Some(at)) if pressed => self.barring = Some(Barring { at: at, x: px, y: py, done: 0.0 }),
            _ => self.barring = None,
        }
    }

    // How far barring a door is, 0 to 1.
    pub fn bar_progress(&self) -> Option<f64> {
        match &self.barring {
            Some(b) => Some((b.done / door::BAR_SECONDS).min(1.0)),
            None => None,
        }
    }

    // Would B bar the door in front of the player?
    pub fn bar_prompt(&self) -> bool {
        match &self.door {
            Some(u) => (u.bare || u.worn) && (u.ahead || u.own) && (!u.occupied || u.own) && (self.player.indoors || u.own || (u.front && u.open)) && self.barring.is_none() && self.loot.container.is_none() && !self.dead && self.player.on_foot,
            None => false,
        }
    }

    // The blows of this step's zombies land on their doors.
    pub fn knock_doors(&mut self, world: &mut World) {
        for i in 0..self.foes.knocks.len() {
            let (at, damage) = self.foes.knocks[i];
            // (a beam behind it takes the blow)
            let broken = match world.beam_at(at) {
                Some(n) => {
                    world.shake_door(at);
                    let _ = self.wear_fort(world, n, damage, false);
                    false
                }
                None => world.hit_door(at, damage),
            };
            let (x, y, z) = world.door_place(at);
            // any door of the house the player is in, and what is near
            let h = &world.slots[at.slot].open[at.house];
            let own = self.player.indoors && (h.cx - self.player.x).abs() < h.reach && (h.cy - self.player.y).abs() < h.reach;
            let near = own || (x - self.player.x).abs().max((y - self.player.y).abs()) < TOLD;
            if near {
                // the screen tells how long the one just struck will hold
                let (left, whole) = world.door_holds(at);
                let left = (left / whole).min(1.0);
                // of several the weakest, and one that is down for as long as it is told
                if self.door_told <= 0.0 || self.door_at == (x, y, z) || left < self.door_left {
                    self.door_left = left;
                    self.door_told = 3.0;
                    self.door_at = (x, y, z);
                }
            }
            self.event(EventKind::DoorHit, x, y, z, damage);
            self.foes.noise(x, y, z, door::THUD);
            if broken {
                self.event(EventKind::DoorBroken, x, y, z, 0.0);
                self.forts_fall(world);
                // who was at the door comes in, and knows for a while where to look
                for k in 0..self.foes.list.len() {
                    let f = &mut self.foes.list[k];
                    let hunts = f.mind == Mind::Hunt || f.mind == Mind::Chase;
                    if hunts && f.alive() && (f.x - x).abs().max((f.y - y).abs()) < BURST {
                        f.hunt = f.hunt.max(BURST_HUNT);
                    }
                }
            }
        }
        self.foes.knocks.clear();
    }
}
