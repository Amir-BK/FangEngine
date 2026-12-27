// survive_timber - what a felled tree does in survival: it is heard as it falls, hits whom and what lies under it as it comes down, falls on
// when what it leant on goes, and is chopped up into wood, a length at a time. Where the log is: logs.rs; the numbers: survival::timber;
// what it breaks goes through survive_harm.rs. Ours, not ZombieGame's.

use survival::bag::Stack;
use survival::breaking;
use survival::foe;
use survival::item;
use survival::timber;

use crate::breakwall::{self, stuff_of, WallHit};
use crate::floors;
use crate::housewalk::{to_local, to_world};
use crate::logs::{self, Log};
use crate::obstacle::Obstacle;
use crate::survive::{Blow, EventKind, Survival, CAR_SHELTER};
use crate::survive_harm::{By, Harmed};
use crate::town::HouseSpec;
use crate::world::World;

const CLEAR: u8 = 0; // where one is to a log that comes down
const UNDER_TRUNK: u8 = 1;
const UNDER_CROWN: u8 = 2;

const EVERY: f64 = 6.0; // game units between the places along a log where what lies under it is looked for
const TOUCHES: f64 = 20.0; // the trunk's lower side this near a top lies on it (its boughs hold it off by some)
const PROPPED: f64 = 24.0; // with its lower side this high above the ground somewhere, something holds it up
const FALLS_ON: f64 = 0.05; // radians more that it can lean make it fall on
const DOWN: f64 = -0.4; // looking down this steeply, one strikes the log one stands on
const BY_THE_LOG: f64 = 6.0; // a blow that passes this near its side meets it
const PAST_END: f64 = 60.0; // a broken end is followed so far on, for the wall it points at
const OFF: f64 = 10.0; // the wood lies this far beside the trunk

// What a blow meets of a log.
#[derive(Clone, Copy)]
pub struct LogHit {
    pub t: f64, // how far along the blow's line
    pub log: usize,
    pub length: u8,
}

// How high the lower side of the trunk at `h` is above the ground there.
fn above(world: &World, l: &Log, h: f64) -> f64 {
    let p = l.point(h);
    p[2] - l.thick(h) - world.footing(p[0], p[1])
}

// Where somebody at (x, y), feet at `feet` and so tall, is to the log as it lies: a roof or a cube over their head that it lies on keeps it off.
fn under(world: &World, l: &Log, x: f64, y: f64, feet: f64, tall: f64, near: &mut Vec<Obstacle>) -> (u8, [f64; 3]) {
    let none = (CLEAR, [0.0, 0.0, 0.0]);
    let (h, away) = match l.beside(x, y) {
        Some(v) => v,
        None => return none,
    };
    if !l.has(l.length_at(h)) {
        return none;
    }
    let p = l.point(h);
    let thick = l.thick(h);
    let wide = l.crown_r * timber::BOUGHS;
    let what = if away < thick + timber::BESIDE && p[2] - thick < feet + tall && p[2] + thick > feet {
        UNDER_TRUNK
    } else if h > l.crown && away < wide && p[2] - wide < feet + tall && p[2] + wide > feet {
        UNDER_CROWN
    } else {
        return none;
    };
    let over = floors::floor(world, x, y, 1.0e9, near).0;
    if over >= feet + tall - 1.0 && p[2] > over {
        return none;
    }
    (what, p)
}

impl World {
    // The first log that lies which a blow from a to b meets, seen from above, by one whose feet are at `feet` and whose blow goes `slope`
    // down or up for each unit ahead. The trunk has to be within reach in height.
    pub fn log_met(&self, a: [f64; 3], b: [f64; 3], feet: f64, slope: f64) -> Option<LogHit> {
        let mut best: Option<LogHit> = None;
        for i in 0..self.logs.list.len() {
            if !self.logs.list[i].lies() {
                continue;
            }
            let l = self.logs.list[i].as_it_lies();
            let o = l.point(0.0);
            let far = l.high + 100.0;
            if (o[0] - a[0]).abs() > far || (o[1] - a[1]).abs() > far {
                continue;
            }
            // the blow's line in the log's own frame: along it and to its side
            let (u0, v0) = ((a[0] - o[0]) * l.ux + (a[1] - o[1]) * l.uy, (a[1] - o[1]) * l.ux - (a[0] - o[0]) * l.uy);
            let (du, dv) = ((b[0] - a[0]) * l.ux + (b[1] - a[1]) * l.uy, (b[1] - a[1]) * l.ux - (b[0] - a[0]) * l.uy);
            for k in 0..l.n {
                if !l.has(k) {
                    continue;
                }
                let (h0, h1) = l.ends(k);
                let (p0, p1) = (l.point(h0), l.point(h1));
                let s0 = (p0[0] - o[0]) * l.ux + (p0[1] - o[1]) * l.uy;
                let s1 = (p1[0] - o[0]) * l.ux + (p1[1] - o[1]) * l.uy;
                let w = l.thick((h0 + h1) * 0.5) + BY_THE_LOG;
                let mut enter = -1.0e9f64;
                let mut leave = 1.0e9f64;
                for (from, by, lo, hi) in [(u0, du, s0, s1), (v0, dv, -w, w)] {
                    if by.abs() < 1.0e-9 {
                        if from < lo || from > hi {
                            leave = -1.0e9;
                        }
                        continue;
                    }
                    let (t0, t1) = ((lo - from) / by, (hi - from) / by);
                    enter = enter.max(t0.min(t1));
                    leave = leave.min(t0.max(t1));
                }
                // (one who stands over it means it only when looking down)
                if enter > leave || leave < 0.0 || enter > 1.0 || (enter <= 0.0 && slope > DOWN) {
                    continue;
                }
                let t = enter.max(0.0);
                if best.map(|m| t >= m.t).unwrap_or(false) {
                    continue;
                }
                let part = ((u0 + du * t - s0) / (s1 - s0).max(1.0e-6)).max(0.0).min(1.0);
                let h = h0 + (h1 - h0) * part;
                let p = l.point(h);
                if p[2] - l.thick(h) < feet + timber::ARMS && p[2] + l.thick(h) > feet - 4.0 {
                    best = Some(LogHit { t: t, log: i, length: k });
                }
            }
        }
        best
    }
}

// Does the trunk pass over where the house at `s` stands?
fn crosses(l: &Log, s: &HouseSpec) -> bool {
    (0..9).any(|k| {
        let p = l.point(l.low() + (l.top() - l.low()) * k as f64 / 8.0);
        crate::housechange::over(s, p[0], p[1], 10.0)
    })
}

impl Survival {
    // Once a step: who has not heard of a fall or a break hears of it, what has come down hits, and one log in turn is asked whether what holds it
    // up is still there.
    pub fn timber_step(&mut self, world: &mut World) {
        if !world.logs.any() {
            return;
        }
        let mut down: Vec<usize> = Vec::new();
        for i in 0..world.logs.list.len() {
            let l = world.logs.list[i];
            if l.flight.map_or(false, |f| f.hit) {
                // one that flies has struck something
                if let Some(f) = world.logs.list[i].flight.as_mut() {
                    f.hit = false;
                }
                down.push(i);
            }
            if l.told == logs::FALLS && l.post != 0 {
                world.logs.list[i].told = logs::HEARD;
            } else if l.told == logs::FALLS {
                if l.part == 0 {
                    self.event(EventKind::TreeFalls, l.x, l.y, l.z, l.high);
                } else {
                    let rim = l.stance().0;
                    self.event(EventKind::TreeFalls, rim[0], rim[1], rim[2], l.top() - l.low());
                }
                world.logs.list[i].told = logs::HEARD;
            }
            if l.told == logs::SNAPS {
                let p = l.point(l.low());
                self.event(EventKind::TreeSnaps, p[0], p[1], p[2], l.high);
                self.debris.burst(p, (l.ux, l.uy), 10, 14.0, breaking::TREE);
                world.logs.list[i].told = logs::HEARD;
            }
            if world.logs.list[i].told == logs::HEARD && world.logs.list[i].lies() {
                world.logs.list[i].told = logs::LANDED;
                down.push(i);
            }
        }
        if !down.is_empty() {
            self.logs_land(world, &down);
        }
        self.breaking.turn = (self.breaking.turn + 1) % world.logs.list.len();
        self.log_leans(world, self.breaking.turn);
    }

    // The house at `s` lies in its rubble: the logs that leaned on it fall on.
    pub(crate) fn logs_come_down(&mut self, world: &mut World, s: &HouseSpec) {
        for i in 0..world.logs.list.len() {
            if crosses(&world.logs.list[i], s) {
                self.log_leans(world, i);
            }
        }
    }

    // What a log leans on can go: then it falls on.
    fn log_leans(&mut self, world: &mut World, i: usize) {
        if world.logs.list[i].told != logs::LANDED {
            return;
        }
        let l = world.logs.list[i].as_it_lies();
        // (a house that is on its way down under it holds it until it lies: then the log comes down onto the rubble)
        if world.ruins.list.iter().any(|r| !r.lies() && crosses(&l, &r.spec)) {
            return;
        }
        let mid = l.point(l.middle());
        let parts = |w: &World| w.logs.list.iter().filter(|q| q.x == l.x && q.y == l.y).count();
        // a part whose lower end nothing holds any more comes off (one whose lowest length is gone has no such end)
        if l.part > 0 && l.has(l.first) && !world.held_up(&l, &mut self.scratch) {
            // (what is not there now would not be seen to hold it)
            if world.all_about(mid[0], mid[1]) {
                let mut off = l;
                world.comes_off(&mut off, l.off.at, l.rest);
                off.told = logs::FALLS;
                if logs::went_far(l.rest, mid, &off) {
                    off.snaps = world.breaks_where(&off, parts(world), false).0;
                }
                world.logs.list[i] = off;
                world.logs.touch();
            }
            return;
        }
        let mut propped = false;
        for k in 0..l.n {
            let (h0, h1) = l.ends(k);
            propped = propped || (l.has(k) && (above(world, &l, (h0 + h1) * 0.5) > PROPPED || above(world, &l, h1) > PROPPED));
        }
        if !propped || !world.all_about(mid[0], mid[1]) {
            return;
        }
        let rest = world.stops_at(&l);
        if rest > l.rest + FALLS_ON {
            world.logs.list[i].falls_on(rest);
            let on = world.logs.list[i];
            if logs::went_far(l.rest, mid, &on) {
                world.logs.list[i].snaps = world.breaks_where(&on, parts(world), false).0;
            }
            world.logs.touch();
        }
    }

    // These logs have come down: the crash, and everybody and everything they come down on. (People first: what is broken sheltered them until now.
    // Whom several parts of one tree hit in one step is hurt once.)
    fn logs_land(&mut self, world: &mut World, down: &[usize]) {
        let landed: Vec<Log> = down.iter().map(|&i| world.logs.list[i].as_it_lies()).collect();
        for (k, l) in landed.iter().enumerate() {
            // (a part that cracked where it lay makes no crash of its own)
            if l.post != 0 {
                let mid = l.point(l.middle());
                self.event(EventKind::Breaks, mid[0], mid[1], mid[2], breaking::LAMP as f64);
                self.crash(breaking::CRASH, mid);
            } else if l.part == 0 || l.takes > 0.0 || l.flight.is_some() {
                let mid = l.point(l.middle());
                let long = if l.part == 0 { l.high } else { l.top() - l.low() };
                self.event(EventKind::TreeDown, mid[0], mid[1], mid[2], long);
                self.crash(breaking::CRASH * breaking::tree_size(l.r).max(1.0), mid);
            }
            if landed[..k].iter().any(|q| q.x == l.x && q.y == l.y) {
                continue;
            }
            let tree: Vec<Log> = landed.iter().filter(|q| q.x == l.x && q.y == l.y).copied().collect();
            self.log_hits_player(world, &tree);
            self.log_hits_npcs(world, &tree);
            self.log_hits_zombies(world, &tree);
        }
        for l in landed.iter() {
            if l.post != 0 {
                self.debris.burst(l.point(l.top()), (l.ux, l.uy), 6, 6.0, breaking::LAMP);
                continue;
            }
            self.log_hits_cube(world, l);
            self.log_hits_house(world, l);
            self.log_hits_things(world, l);
            self.log_bits(l);
        }
    }

    fn log_hits_player(&mut self, world: &World, tree: &[Log]) {
        if self.dead {
            return;
        }
        let p = self.player;
        let tall = timber::TALL + (timber::PRONE - timber::TALL) * p.low;
        let shut = !p.on_foot && self.ride.is_none();
        let mut worst = 0.0;
        let mut by = [0.0; 3];
        for l in tree.iter() {
            let (what, from) = under(world, l, p.x, p.y, p.z, tall, &mut self.scratch);
            let harm = match what {
                // (hurt_player takes less of a blow from who sits in something: this is what is lost)
                UNDER_TRUNK => if l.post != 0 { timber::UNDER_POST } else if shut { timber::SHUT_IN / CAR_SHELTER } else { timber::UNDER_TRUNK },
                UNDER_CROWN => if shut { 0.0 } else { timber::UNDER_CROWN },
                _ => 0.0,
            };
            if harm > worst {
                worst = harm;
                by = from;
            }
        }
        if worst > 0.0 {
            self.hurt_player_by(Blow::Tree, worst, by, false);
        }
    }

    fn log_hits_npcs(&mut self, world: &World, tree: &[Log]) {
        let mut hit: Vec<(u32, f64, [f64; 3])> = Vec::new();
        for n in self.npcs.list.iter() {
            if n.dead || n.aloft() {
                continue;
            }
            let p = n.place();
            let mut worst = (CLEAR, [0.0; 3]);
            for l in tree.iter() {
                let (what, from) = under(world, l, p[0], p[1], p[2], timber::TALL, &mut self.scratch);
                // (under a trunk is worse than under a crown)
                if what != CLEAR && (worst.0 == CLEAR || what == UNDER_TRUNK) {
                    worst = (what, from);
                }
            }
            if tree[0].post != 0 && worst.0 != CLEAR {
                hit.push((n.id, timber::UNDER_POST, worst.1));
            } else if worst.0 != CLEAR {
                hit.push((n.id, if worst.0 == UNDER_TRUNK { timber::UNDER_TRUNK } else { timber::UNDER_CROWN }, worst.1));
            }
        }
        for (id, harm, from) in hit {
            self.npc_wounded(id, harm, false, 0, from);
        }
    }

    fn log_hits_zombies(&mut self, world: &World, tree: &[Log]) {
        for i in 0..self.foes.list.len() {
            let z = self.foes.list[i];
            if !z.alive() {
                continue;
            }
            let def = foe::def(z.kind);
            let tall = if z.knock > 0.0 { timber::PRONE } else { timber::TALL * def.scale };
            let mut worst = (CLEAR, [0.0; 3]);
            for l in tree.iter() {
                let (what, from) = under(world, l, z.x, z.y, z.z, tall, &mut self.scratch);
                if what != CLEAR && (worst.0 == CLEAR || what == UNDER_TRUNK) {
                    worst = (what, from);
                }
            }
            let harm = match worst.0 {
                UNDER_TRUNK => if z.kind == foe::BRUTE { def.hp * timber::BRUTE_LOSES } else { z.hp + 1.0 },
                UNDER_CROWN => foe::def(foe::WALKER).hp * timber::BRUSHED,
                _ => continue,
            };
            let _ = self.hurt_zombie(world, i, harm, false, worst.1[0], worst.1[1], timber::REELS, 0.0);
        }
    }

    // The cube that holds it up, if one does: the one its trunk lies closest on.
    fn log_hits_cube(&mut self, world: &mut World, l: &Log) {
        if !world.blocks.any() {
            return;
        }
        let mut best = TOUCHES;
        let mut held = None;
        let mut h = l.low();
        while h <= l.top() {
            if l.has(l.length_at(h)) {
                let p = l.point(h);
                let lower = p[2] - l.thick(h);
                for i in 0..world.blocks.list.len() {
                    let b = &world.blocks.list[i];
                    let (u, v) = b.local(p[0], p[1]);
                    if b.has(p[0], p[1]) && (lower - b.height(u, v)).abs() < best {
                        best = (lower - b.height(u, v)).abs();
                        held = Some(i);
                    }
                }
            }
            h += EVERY;
        }
        if let Some(i) = held {
            let _ = self.harm(world, Harmed::Block(i), timber::CUBE_LOSES, By::Tree);
        }
    }

    // A house it leans on: pieces of the top row of the outer wall go where the trunk crosses it.
    fn log_hits_house(&mut self, world: &mut World, l: &Log) {
        if !world.houses {
            return;
        }
        let mid = l.point(l.middle());
        // (one whose end has broken off may stop just past the eaves: its line is followed on to the wall)
        let end = if l.end < l.n { l.top() + PAST_END } else { l.top() };
        let mut hits: Vec<WallHit> = Vec::new();
        for i in 0..world.slots.len() {
            if !world.slots[i].live {
                continue;
            }
            for k in 0..world.slots[i].open.len() {
                if hits.len() >= timber::PIECES {
                    break;
                }
                let house = &world.slots[i].open[k];
                if (house.cx - mid[0]).abs() > house.reach + l.high || (house.cy - mid[1]).abs() > house.reach + l.high {
                    continue;
                }
                let top = house.storeys - 1;
                let (a0, a1, f0, f1) = house.foot(top);
                let mut before: Option<(f64, f64)> = None;
                let mut cross: Option<(bool, f64, f64, f64)> = None; // the wall it crosses: along a or f, where, which way in, and at what
                let mut leans = false;
                let mut h = l.low();
                while h <= end {
                    let p = l.point(h);
                    let (a, f) = to_local(&house.spec, p[0], p[1]);
                    if a >= a0 && a <= a1 && f >= f0 && f <= f1 && l.has(l.length_at(h.min(l.top() - 0.001))) {
                        leans = leans || p[2] - l.thick(h) < floors::floor(world, p[0], p[1], 1.0e9, &mut self.scratch).0 + TOUCHES;
                        if let (None, Some((pa, pf))) = (cross, before) {
                            cross = if pa < a0 {
                                Some((true, a0, 1.0, pf + (f - pf) * (a0 - pa) / (a - pa)))
                            } else if pa > a1 {
                                Some((true, a1, -1.0, pf + (f - pf) * (a1 - pa) / (a - pa)))
                            } else if pf < f0 {
                                Some((false, f0, 1.0, pa + (a - pa) * (f0 - pf) / (f - pf)))
                            } else if pf > f1 {
                                Some((false, f1, -1.0, pa + (a - pa) * (f1 - pf) / (f - pf)))
                            } else {
                                None
                            };
                        }
                    }
                    before = if a >= a0 && a <= a1 && f >= f0 && f <= f1 { None } else { Some((a, f)) };
                    h += EVERY;
                }
                let (at_a, wall, inward, u) = match (cross, leans) {
                    (Some(c), true) => c,
                    _ => continue,
                };
                let z = house.ceil_z(top) - 6.0;
                let wide = l.r * 0.7 + 8.0;
                for off in [0.0, -wide, wide] {
                    let at = |v: f64| if at_a { to_world(&house.spec, v, u + off) } else { to_world(&house.spec, u + off, v) };
                    let (p, q) = (at(wall - inward * 14.0), at(wall + inward * 14.0));
                    if let Some(m) = world.wall_met([p.0, p.1, z], [q.0, q.1, z], true) {
                        if m.slot == i && m.house == k && hits.len() < timber::PIECES && !hits.iter().any(|h| h.slot == i && h.house == k && breakwall::same(&h.cut, &m.cut)) {
                            hits.push(m);
                        }
                    }
                }
            }
        }
        for m in hits {
            let part = match m.stuff {
                breaking::BRICK => timber::BRICK_LOSES,
                breaking::CONCRETE => 0.0,
                _ => 1.0,
            };
            let _ = self.harm(world, Harmed::Wall(m, (l.ux, l.uy)), part, By::Tree);
        }
    }

    // Fences, hedges, posts, lamps, benches and sheds under the trunk where it comes down on them.
    fn log_hits_things(&mut self, world: &mut World, l: &Log) {
        let mut met: Vec<(Obstacle, u8, f64)> = Vec::new();
        let mut h = l.low();
        while h <= l.top() && met.len() < timber::THINGS {
            if l.has(l.length_at(h)) {
                let p = l.point(h);
                let thick = l.thick(h);
                world.obstacles_near(p[0], p[1], thick, &mut self.scratch);
                for k in 0..self.scratch.len() {
                    let o = self.scratch[k];
                    let (stuff, size) = match stuff_of(&o) {
                        Some(s) => s,
                        None => continue,
                    };
                    if stuff == breaking::TREE || stuff == breaking::STONE || stuff == breaking::CAR || met.len() >= timber::THINGS {
                        continue;
                    }
                    let (mut x, mut y) = (p[0], p[1]);
                    if p[2] - thick > o.top + o.rise + TOUCHES || p[2] + thick < o.z0 || !o.push_out(&mut x, &mut y, thick) {
                        continue;
                    }
                    if !met.iter().any(|m| m.0.x == o.x && m.0.y == o.y && m.0.kind == o.kind) {
                        met.push((o, stuff, size));
                    }
                }
            }
            h += EVERY;
        }
        if !met.is_empty() {
            let _ = self.harm(world, Harmed::Things(met, (l.ux, l.uy)), 1.0, By::Tree);
        }
    }

    // Chips along the trunk and leaves in the crown.
    fn log_bits(&mut self, l: &Log) {
        for k in 0..4 {
            let h = l.low() + (l.top() - l.low()) * (0.12 + 0.22 * (k as f64));
            if l.has(l.length_at(h)) {
                self.debris.burst(l.point(h), (l.ux, l.uy), 4, 14.0, breaking::TREE);
            }
        }
        for k in 0..3 {
            let h = l.crown + (l.high - l.crown) * (0.2 + 0.3 * (k as f64));
            if l.has(l.length_at(h)) {
                self.debris.burst(l.point(h), (l.ux, l.uy), 8, l.crown_r * 0.6, breaking::LEAVES);
            }
        }
    }

    // A blow of weapon `w` on a length of a log. One that gives way leaves its wood; a part that hangs is cut through as a whole.
    pub(crate) fn chop_log(&mut self, world: &mut World, m: &LogHit, w: u8, at: [f64; 3], way: (f64, f64)) {
        self.fight.mark(at, false);
        let l = world.logs.list[m.log].as_it_lies();
        let stuff = if l.post != 0 { breaking::LAMP } else { breaking::TREE };
        self.event(EventKind::Chop, at[0], at[1], at[2], stuff as f64);
        self.loud(breaking::KNOCK);
        let part = if l.post != 0 { breaking::blow(w, stuff, 1.0) * 2.0 } else { timber::chop(w) };
        if part <= 0.0 {
            self.tell(stuff, 1.0, true);
            return;
        }
        let k = m.length;
        // with more of it up in the air beyond, all that is beyond goes with the struck length, and is as strong as that together
        let mut hangs = false;
        for j in (k + 1)..l.end {
            let (h0, h1) = l.ends(j);
            hangs = hangs || (l.has(j) && (above(world, &l, (h0 + h1) * 0.5) > timber::HANGS || above(world, &l, h1) > timber::HANGS));
        }
        let end = if hangs { l.end } else { k + 1 };
        let mut together = 0;
        for j in k..end {
            together += if l.has(j) { 1 } else { 0 };
        }
        let left = (if l.at == k { l.left } else { 1.0 }) - part / (together as f64);
        world.logs.list[m.log].at = k;
        world.logs.list[m.log].left = if left > 1.0e-6 { left } else { 0.0 };
        if left > 1.0e-6 {
            self.debris.burst(at, way, 2, 4.0, stuff);
            self.tell(stuff, left, false);
            return;
        }
        for j in k..end {
            if !l.has(j) {
                continue;
            }
            world.logs.list[m.log].gone |= 1 << (j as u16);
            let (h0, h1) = l.ends(j);
            let mid = (h0 + h1) * 0.5;
            let p = l.point(mid);
            // beside its middle, on the player's side
            let (mut sx, mut sy) = (-l.uy, l.ux);
            if (self.player.x - p[0]) * sx + (self.player.y - p[1]) * sy < 0.0 {
                sx = -sx;
                sy = -sy;
            }
            let off = l.thick(mid) + OFF;
            let (x, y) = (p[0] + sx * off, p[1] + sy * off);
            let lies = world.stand(x, y, world.footing(x, y));
            let left = if l.post != 0 { Stack { item: item::SCRAP, count: 1 } } else { Stack { item: item::WOOD, count: timber::wood(j, l.n, l.r, l.crown / l.high) } };
            self.drop_stack(left, x, y, lies);
            self.debris.burst(p, way, 6, (h1 - h0) * 0.3, stuff);
            self.breaking.broken += 1;
        }
        world.logs.touch();
        let (h0, h1) = l.ends(k);
        let p = l.point((h0 + h1) * 0.5);
        self.event(EventKind::Breaks, p[0], p[1], p[2], stuff as f64);
        self.tell(stuff, 0.0, false);
        // a part of which nothing is left is gone (the stump stays)
        if l.part > 0 && world.logs.list[m.log].is_stump() {
            world.logs.list.remove(m.log);
            world.logs.touch();
        } else if hangs {
            self.log_leans(world, m.log); // what is left may not be held up any more
        }
        // nor may the other parts of the tree
        for i in 0..world.logs.list.len() {
            let q = world.logs.list[i];
            if q.x == l.x && q.y == l.y && q.part != l.part {
                self.log_leans(world, i);
            }
        }
    }
}
