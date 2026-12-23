// survive_doors - the doors of the survival game: E opens and shuts the one in front of the player, and zombies that hunt somebody
// behind a shut one beat it down. Rules: survival::door; the doors themselves: doors.rs. A door does not shut on anybody.

use survival::door;
use survival::senses::Mind;

use crate::doors::{hole, DoorAt};
use crate::housewalk::{to_local, to_world, Block, HEAD};
use crate::survive::{EventKind, Survival};
use crate::survive_foes::wall_radius;
use crate::world::World;

const BODY: f64 = 12.0; // the player's radius
const EYE: f64 = 40.0; // what one sees from, above the feet
const LOOK_COST: f64 = 60.0; // of two doors in reach the one looked at goes first: game units for a quarter turn away from it
const TOLD: f64 = 500.0; // the screen tells of blows on a door this near
const BURST: f64 = 260.0; // when a door breaks, those who hunt somebody this near it
const BURST_HUNT: f64 = 30.0; // still know for so many seconds where the player is

// A door being barred: which, where the player stood when it began, and for how long.
#[derive(Clone, Copy)]
pub struct Barring {
    pub at: DoorAt,
    pub x: f64,
    pub y: f64,
    pub done: f64,
}

// What E would do to a door.
#[derive(Clone, Copy)]
pub struct DoorUse {
    pub at: DoorAt,
    pub open: bool,     // it stands open
    pub occupied: bool, // somebody is in the way of shutting it
    pub barred: bool,   // bars hold it: E takes them off
    pub bare: bool,     // it is shut and may be barred
}

// Is a disc of radius r at (a, f), feet at z, in the box?
fn stands_in(b: &Block, a: f64, f: f64, z: f64, r: f64) -> bool {
    let ea = a - a.max(b.a0).min(b.a1);
    let ef = f - f.max(b.f0).min(b.f1);
    ea * ea + ef * ef < r * r && z + HEAD > b.z0 && z < b.z1
}

impl Survival {
    // The door E would work, if none of its score is better than `best` (less is better, as in survive_loot.rs).
    pub fn find_door(&mut self, world: &World, best: f64) -> Option<DoorUse> {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let mut near = 1.0e9;
        let mut found: Option<DoorUse> = None;
        let ccx = (px / 1000.0).floor() as i32;
        let ccy = (py / 1000.0).floor() as i32;
        for cy in (ccy - 1)..(ccy + 2) {
            for cx in (ccx - 1)..(ccx + 2) {
                let slot = match world.get(cx, cy) {
                    Some(i) => i,
                    None => continue,
                };
                for k in 0..world.slots[slot].open.len() {
                    let h = &world.slots[slot].open[k];
                    if (h.cx - px).abs() > h.reach || (h.cy - py).abs() > h.reach {
                        continue;
                    }
                    let (a, f) = to_local(&h.spec, px, py);
                    for n in 0..h.doors.len() {
                        let d = &h.doors[n];
                        let b = hole(&h.cuts[d.cut]);
                        let (ma, mf) = ((b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
                        let whole = ((ma - a) * (ma - a) + (mf - f) * (mf - f)).sqrt();
                        if d.hp <= 0.0 || whole > door::REACH || pz + HEAD < b.z0 || pz > b.z0 + HEAD || b.has(a, f) {
                            continue;
                        }
                        let (qa, qf) = (a.max(b.a0).min(b.a1), f.max(b.f0).min(b.f1));
                        let gap = ((qa - a) * (qa - a) + (qf - f) * (qf - f)).sqrt();
                        let q = to_world(&h.spec, qa, qf);
                        let m = to_world(&h.spec, ma, mf);
                        let to_near = self.facing(q.0 - px, q.1 - py, gap.max(1.0));
                        let to_mid = self.facing(m.0 - px, m.1 - py, whole.max(1.0));
                        let s = match crate::survive_loot::score_of(gap, to_near.max(to_mid)) {
                            Some(s) => s,
                            None => continue,
                        };
                        let look = -((fang::math::sin(self.gaze) as f64) * (m.0 - px) + (fang::math::cos(self.gaze) as f64) * (m.1 - py)) / whole.max(1.0);
                        if s >= best || s + LOOK_COST * (1.0 - look) >= near {
                            continue;
                        }
                        let s = s + LOOK_COST * (1.0 - look);
                        // a clear line, to a point a little on this side of it
                        let back = if gap > 6.0 { 3.0 / gap } else { 0.0 };
                        let to = [q.0 + (px - q.0) * back, q.1 + (py - q.1) * back, pz + EYE];
                        if world.sight_blocked([px, py, pz + EYE], to, &mut self.scratch).is_some() {
                            continue;
                        }
                        near = s;
                        found = Some(DoorUse { at: DoorAt { slot: slot, house: k, n: n }, open: d.open, occupied: false, barred: d.hp > world.doors.full, bare: !d.open && !d.barred });
                    }
                }
            }
        }
        if let Some(u) = found.as_mut() {
            u.occupied = u.open && self.occupied(world, u.at);
        }
        found
    }

    // Does the player or a living zombie stand in a doorway?
    fn occupied(&self, world: &World, at: DoorAt) -> bool {
        let h = &world.slots[at.slot].open[at.house];
        let b = hole(&h.cuts[h.doors[at.n].cut]);
        let (a, f) = to_local(&h.spec, self.player.x, self.player.y);
        if stands_in(&b, a, f, self.player.z, BODY - 1.0) {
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
        false
    }

    // E on a door.
    pub fn use_door(&mut self, world: &mut World, u: DoorUse) {
        if u.occupied {
            return;
        }
        let (x, y, z) = world.door_place(u.at);
        if u.barred {
            world.unbar_door(u.at, door::BARS);
            self.event(EventKind::Barred, x, y, z, 0.0);
            return;
        }
        world.set_door(u.at, !u.open);
        self.event(EventKind::Door, x, y, z, if u.open { 0.0 } else { 1.0 });
    }

    // B at a shut door, and the seconds after it: barring takes a while of standing still, and a blow or a step ends it.
    pub fn bar_step(&mut self, world: &mut World, pressed: bool, dt: f64) {
        self.door_told = (self.door_told - dt).max(0.0);
        let struck = self.events.iter().any(|e| e.kind == EventKind::Hurt && (e.x != self.player.x || e.y != self.player.y));
        let here = match &self.door {
            Some(u) if u.bare && !struck && !self.ui_open() && self.loot.search.is_none() => Some(u.at),
            _ => None,
        };
        let (px, py) = (self.player.x, self.player.y);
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
                    world.bar_door(at, door::BARS);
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
            Some(u) => u.bare && self.barring.is_none() && self.loot.container.is_none() && !self.dead && self.player.on_foot,
            None => false,
        }
    }

    // The blows of this step's zombies land on their doors.
    pub fn knock_doors(&mut self, world: &mut World) {
        for i in 0..self.foes.knocks.len() {
            let (at, damage) = self.foes.knocks[i];
            let broken = world.hit_door(at, damage);
            let (x, y, z) = world.door_place(at);
            let near = (x - self.player.x).abs().max((y - self.player.y).abs()) < TOLD;
            if near {
                // the screen tells how long the one just struck will hold
                let whole = world.doors.full + if world.door_barred(at) { door::BARS } else { 0.0 };
                self.door_left = (world.door_hp(at).max(0.0) / whole).min(1.0);
                self.door_told = 3.0;
                self.door_at = (x, y, z);
            }
            self.event(EventKind::DoorHit, x, y, z, damage);
            self.foes.noise(x, y, z, door::THUD);
            if broken {
                self.event(EventKind::DoorBroken, x, y, z, 0.0);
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
