// survive_collapse - what a house that gives way does in survival (docs/design/destruction.md, "Houses"): it groans while it still stands and cracks when too
// little of it holds. Which house it is and where its rubble lies: ruins.rs; the numbers: survival::collapse; where its pieces go: survive_break.rs. A world
// in which no house loses a piece is as it was. Ours, not ZombieGame's.

use survival::breaking;
use survival::collapse;
use survival::foe;
use survival::timber;

use crate::airdrop::Air;
use crate::character::Character;
use crate::housechange;
use crate::housewalk::HouseWalk;
use crate::ruins;
use crate::survive::{EventKind, Survival};
use crate::survive_foes::Zombie;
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

// Of a house that is on its way down: whom it has hurt already, so that nobody is hurt again when it lies.
struct Falling {
    lot: (f64, f64),
    player: bool,
    npcs: Vec<u32>,
}

// What survival keeps of the houses that give way.
pub struct Collapses {
    asked: Vec<(f64, f64)>,        // the lots of the houses that lost a piece of the ground floor's outer wall in this step,
    groaned: Vec<(f64, f64, f64)>, // of those that have groaned the lot, and when it was last heard (Survival::seconds),
    pub first: Option<(f64, f64)>, // and the middle of one that groans for the first time in this step
    falling: Vec<Falling>,         // and those that are on their way down
}

impl Collapses {
    pub fn new() -> Collapses {
        Collapses { asked: Vec::new(), groaned: Vec::new(), first: None, falling: Vec::new() }
    }

    // A piece that helps to hold up the house of this lot has gone.
    pub(crate) fn lost(&mut self, lot_x: f64, lot_y: f64) {
        if !self.asked.iter().any(|a| a.0 == lot_x && a.1 == lot_y) {
            self.asked.push((lot_x, lot_y));
        }
    }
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
                self.house_falls(ch, before, &s, x, y);
            } else if told == ruins::HEARD && lies {
                world.ruins.list[k].told = ruins::LANDED;
                self.house_lands(world, ch, &s, x, y);
            }
        }
        // (one that `undo` has put back)
        let list = &world.ruins.list;
        self.collapse.falling.retain(|f| list.iter().any(|r| r.spec.lcx == f.lot.0 && r.spec.lcy == f.lot.1));
    }

    // It gives way: whoever is in it is hit, and the zombies in it are under it for good.
    fn house_falls(&mut self, ch: &Character, before: (f64, f64, f64), s: &HouseSpec, x: f64, y: f64) {
        let amount = if ruins::stuff_of(s) == Some(breaking::SIDING) { s.base - s.top() } else { s.top() - s.base };
        self.event(EventKind::HouseFalls, x, y, s.base, amount);
        self.foes.noise(x, y, s.base, collapse::FALL_HEARD);
        let mut hit = Falling { lot: (s.lcx, s.lcy), player: false, npcs: Vec::new() };

        let near = (before.0 - ch.x).abs() < 60.0 && (before.1 - ch.y).abs() < 60.0;
        let z = if near { before.2.max(ch.z) } else { ch.z };
        let how = under(s, ch.x, ch.y, z, 0.0);
        if how != CLEAR && !self.dead {
            self.hurt_player(if how == INSIDE { collapse::INSIDE } else { collapse::INSIDE * 0.5 }, x, y, s.base, false);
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
            if n.air != Air::No || !housechange::over(s, p[0], p[1], 0.0) {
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
        self.collapse.falling.push(hit);
    }

    // It lies: whoever stood by it is struck by what flew, once.
    fn house_lands(&mut self, world: &World, ch: &Character, s: &HouseSpec, x: f64, y: f64) {
        let lot = (s.lcx, s.lcy);
        let mut hit = Falling { lot: lot, player: false, npcs: Vec::new() };
        if let Some(k) = self.collapse.falling.iter().position(|f| f.lot == lot) {
            hit = self.collapse.falling.remove(k);
        }
        let top = s.top();
        let by = |px: f64, py: f64, pz: f64| housechange::over(s, px, py, collapse::NEAR) && pz < top && pz > s.base - 100.0;
        // (in a vehicle nothing comes to one)
        let inside = !self.player.on_foot && self.ride.is_none();
        if !hit.player && !inside && !self.dead && by(ch.x, ch.y, ch.z) {
            self.hurt_player(collapse::BESIDE, x, y, s.base, false);
        }
        let mut ids: Vec<u32> = Vec::new();
        for n in self.npcs.list.iter() {
            let p = n.place();
            if n.air == Air::No && !n.dead && by(p[0], p[1], p[2]) && !hit.npcs.contains(&n.id) {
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
            !(n.dead && n.air == Air::No && under(s, p[0], p[1], p[2], 0.0) != CLEAR)
        });
    }

    // One that a falling house has killed counts as the player's.
    fn collapse_kill(&mut self, z: &Zombie) {
        self.kills += 1;
        if self.mode.rewards {
            self.needs.stamina = (self.needs.stamina + survival::needs::KILL_STAMINA).min(survival::needs::MAX);
        }
        self.event(EventKind::ZombieDied, z.x, z.y, z.z, z.kind as f64);
    }

    // Once a step, when all blows have landed: each house that lost a piece is asked once how it stands. (One that cracks cannot be saved.)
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
            let (spec, held) = match open_house(world, lx, ly) {
                Some(h) => (h.spec, h.held(&world.doors)),
                None => continue,
            };
            let stuff = match ruins::stuff_of(&spec) {
                Some(k) => k,
                None => continue,
            };
            let how = collapse::state(&held);
            if how == collapse::FIRM {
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
                }
            }
            self.event(EventKind::HouseGroans, x, y, z, amount);
            self.foes.noise(x, y, z, collapse::GROAN_HEARD);
        }
    }
}
