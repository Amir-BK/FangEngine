// survive_doors - the doors of the survival game: E opens and shuts the one in front of the player, and zombies that hunt somebody
// behind a shut one beat it down. Rules: survival::door; the doors themselves: doors.rs. A door does not shut on anybody.

use fang::math::{cos, sin};
use survival::door;

use crate::doors::{hole, DoorAt};
use crate::housewalk::{to_local, to_world, Block, HEAD};
use crate::survive::{EventKind, Survival};
use crate::survive_foes::wall_radius;
use crate::world::World;

const BODY: f64 = 12.0; // the player's radius
const EYE: f64 = 40.0; // what one sees from, above the feet

// What E would do to a door.
#[derive(Clone, Copy)]
pub struct DoorUse {
    pub at: DoorAt,
    pub open: bool,     // it stands open
    pub occupied: bool, // somebody is in the way of shutting it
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
        let ahead_x = -(sin(self.player.yaw) as f64);
        let ahead_y = -(cos(self.player.yaw) as f64);
        let mut near = best;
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
                        let (mut ma, mf) = ((b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
                        if h.spec.civic == crate::sites::HANGAR || crate::barn::is(h.spec.civic) && h.cuts[d.cut].front {
                            ma = a.max(b.a0 + 21.0).min(b.a1 - 21.0); // the big door is worked from anywhere before it
                        }
                        let whole = ((ma - a) * (ma - a) + (mf - f) * (mf - f)).sqrt();
                        if d.hp <= 0.0 || whole > door::REACH || pz + HEAD < b.z0 || pz > b.z0 + HEAD || b.has(a, f) {
                            continue;
                        }
                        let (qa, qf) = (a.max(b.a0).min(b.a1), f.max(b.f0).min(b.f1));
                        let gap = ((qa - a) * (qa - a) + (qf - f) * (qf - f)).sqrt();
                        let q = to_world(&h.spec, qa, qf);
                        let m = to_world(&h.spec, ma, mf);
                        let to_near = ((q.0 - px) * ahead_x + (q.1 - py) * ahead_y) / gap.max(1.0);
                        let to_mid = ((m.0 - px) * ahead_x + (m.1 - py) * ahead_y) / whole.max(1.0);
                        let s = match crate::survive_loot::score_of(gap, to_near.max(to_mid)) {
                            Some(s) => s,
                            None => continue,
                        };
                        if s >= near {
                            continue;
                        }
                        // a clear line, to a point a little on this side of it
                        let back = if gap > 6.0 { 3.0 / gap } else { 0.0 };
                        let to = [q.0 + (px - q.0) * back, q.1 + (py - q.1) * back, pz + EYE];
                        if world.sight_blocked([px, py, pz + EYE], to, &mut self.scratch).is_some() {
                            continue;
                        }
                        near = s;
                        found = Some(DoorUse { at: DoorAt { slot: slot, house: k, n: n }, open: d.open, occupied: false });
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
        world.set_door(u.at, !u.open);
        let (x, y, z) = world.door_place(u.at);
        self.event(EventKind::Door, x, y, z, if u.open { 0.0 } else { 1.0 });
    }

    // The blows of this step's zombies land on their doors.
    pub fn knock_doors(&mut self, world: &mut World) {
        for i in 0..self.foes.knocks.len() {
            let (at, damage) = self.foes.knocks[i];
            let broken = world.hit_door(at, damage);
            let (x, y, z) = world.door_place(at);
            self.event(EventKind::DoorHit, x, y, z, damage);
            self.foes.noise(x, y, z, door::THUD);
            if broken {
                self.event(EventKind::DoorBroken, x, y, z, 0.0);
            }
        }
        self.foes.knocks.clear();
    }
}
