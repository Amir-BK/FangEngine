// survive_timber - what a felled tree does in survival: it is heard as it falls, hits whom and what lies under it as it comes down, falls on
// when what it leant on goes, and is chopped up into wood, a length at a time. Where the log is: logs.rs; the numbers: survival::timber;
// what it breaks goes through survive_harm.rs. Ours, not ZombieGame's.

use survival::bag::Stack;
use survival::breaking;
use survival::collapse;
use survival::foe;
use survival::item;
use survival::timber;
use worldgen::furnish;

use crate::breakwall::{self, stuff_of, WallHit};
use crate::doors::DoorAt;
use crate::floors;
use crate::housechange;
use crate::housewalk::{self, to_local, to_world, HouseWalk};
use crate::logs::{self, Log};
use crate::obstacle::Obstacle;
use crate::roofs::{self, RoofHole};
use crate::ruins;
use crate::survive::{Blow, EventKind, Survival, CAR_SHELTER};
use crate::survive_harm::{By, Harmed};
use crate::town::{self, HouseSpec};
use crate::world::World;
use crate::wreck::{made_of, PieceHit};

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
const LIES_MOST: f64 = 2.2; // radians: no lower does a trunk come to lie on a wall
const HOLE_MORE: f64 = 14.0; // a hole reaches so far past what it is made for: its torn ends are narrow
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

// Does any of the lengths beyond the k-th hang in the air?
pub(crate) fn hangs_beyond(world: &World, l: &Log, k: u8) -> bool {
    ((k + 1)..l.end).any(|j| {
        let (h0, h1) = l.ends(j);
        l.has(j) && (above(world, l, (h0 + h1) * 0.5) > timber::HANGS || above(world, l, h1) > timber::HANGS)
    })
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

// Where a log comes into a house through an outer wall: the side of it (Cut::side), where along that, and how far along the log.
#[derive(Clone, Copy)]
struct Cross {
    side: i32,
    u: f64,
    h: f64,
}

// How a log that lies is to a house: the wall it comes in through from outside, whether its trunk rests on it, and how far along it the house is.
struct Meet {
    cross: Option<Cross>,
    over: bool,
    from: f64,
}

fn meets(world: &World, house: &HouseWalk, l: &Log, near: &mut Vec<Obstacle>) -> Meet {
    let (a0, a1, f0, f1) = house.foot(house.storeys - 1);
    // (one whose end has broken off may stop just past the eaves: its line is followed on to the wall)
    let end = if l.end < l.n { l.top() + PAST_END } else { l.top() };
    let mut before: Option<(f64, f64, f64)> = None;
    let mut meet = Meet { cross: None, over: false, from: end };
    let mut h = l.low();
    while h <= end {
        let p = l.point(h);
        let (a, f) = to_local(&house.spec, p[0], p[1]);
        let inside = a >= a0 && a <= a1 && f >= f0 && f <= f1;
        if inside {
            meet.from = meet.from.min(h);
            if !meet.over && l.has(l.length_at(h.min(l.top() - 0.001))) && p[2] > house.spec.base {
                meet.over = p[2] - l.thick(h) < world.bears(p[0], p[1], 1.0e9, near) + TOUCHES;
            }
            if let (None, Some((pa, pf, ph))) = (meet.cross, before) {
                // the wall it has crossed since: where along it, and how far along the way from the last place
                let cross = if pa < a0 {
                    Some((2, pf + (f - pf) * (a0 - pa) / (a - pa), (a0 - pa) / (a - pa)))
                } else if pa > a1 {
                    Some((3, pf + (f - pf) * (a1 - pa) / (a - pa), (a1 - pa) / (a - pa)))
                } else if pf < f0 {
                    Some((0, pa + (a - pa) * (f0 - pf) / (f - pf), (f0 - pf) / (f - pf)))
                } else if pf > f1 {
                    Some((1, pa + (a - pa) * (f1 - pf) / (f - pf), (f1 - pf) / (f - pf)))
                } else {
                    None
                };
                meet.cross = cross.map(|(side, u, t)| Cross { side: side, u: u, h: ph + (h - ph) * t });
            }
        }
        before = if inside { None } else { Some((a, f, h)) };
        h += EVERY;
    }
    meet
}

// The open house a log comes to first along itself, and how.
fn house_met(world: &World, l: &Log) -> Option<(usize, usize, Meet)> {
    let mid = l.point(l.middle());
    let mut near: Vec<Obstacle> = Vec::new();
    let mut best: Option<(usize, usize, Meet)> = None;
    for i in 0..world.slots.len() {
        if !world.slots[i].live {
            continue;
        }
        for k in 0..world.slots[i].open.len() {
            let house = &world.slots[i].open[k];
            if (house.cx - mid[0]).abs() > house.reach + l.high || (house.cy - mid[1]).abs() > house.reach + l.high {
                continue;
            }
            let meet = meets(world, house, l, &mut near);
            if meet.over && best.as_ref().map_or(true, |b| meet.from < b.2.from) {
                best = Some((i, k, meet));
            }
        }
    }
    best
}

// Breaks the roof open along a trunk, above the line on which it can come to rest: `left` of its blow is spent on it, of `all` it struck with.
fn breaks_roof(world: &mut World, slot: usize, k: usize, l: &Log, cross: Option<Cross>, left: f64, all: f64) -> Option<RoofHole> {
    let spec = world.slots[slot].open[k].spec;
    if !roofs::may_open(&spec) {
        return None;
    }
    let shape = town::house_obstacle(&spec);
    let (ux, uy) = (l.ux, l.uy);
    let rim = l.rim();
    // how far from the lower rim, in plan, a place is along the trunk's way
    let along = |x: f64, y: f64| (x - rim[0]) * ux + (y - rim[1]) * uy;
    let (d0, d1, h_mid) = match cross {
        Some(cross) => {
            let p = l.point(cross.h);
            let wall = along(p[0], p[1]);
            let top = world.wall_top(&world.slots[slot].open[k], cross.side, cross.u);
            let lean = l.lean_onto(wall.max(1.0), top).max(l.rest).min(LIES_MOST);
            let lie = l.line(rim, (ux, uy), lean);
            let off = along(lie.x, lie.y);
            let mut last = wall;
            let mut d = wall + EVERY;
            loop {
                let h = (d - off) / lie.out.max(0.05);
                let q = lie.point(h);
                if h > l.top() + 10.0 || !housechange::over(&spec, q[0], q[1], 0.0) || shape.roof_at(q[0], q[1]) + town::ROOF_THICK <= q[2] - l.thick(h) {
                    break;
                }
                last = d;
                d += EVERY;
            }
            // (and no farther than what is left of the blow goes)
            let each = if spec.pitched { timber::ROOF_TILED } else { timber::ROOF_FLAT };
            let long = (last - wall).min(left / each * 100.0);
            if long < timber::HOLE_LEAST {
                return None;
            }
            (wall - timber::HOLE_EAVES, wall + long, (wall + long * 0.5 - off) / lie.out.max(0.05))
        }
        // a part that lies on the roof by itself goes in under its middle, and one end stays where it is
        None => {
            if all <= timber::PART_THROUGH {
                return None;
            }
            let lie = l.in_the_end();
            let off = along(lie.x, lie.y);
            let from = l.low() + (l.top() - l.low()) * (1.0 - timber::PART_HOLE);
            let (mut d0, mut d1) = (off + from * lie.out, off + l.top() * lie.out);
            // (what of it is over the house)
            while d0 < d1 && !housechange::over(&spec, rim[0] + ux * d0, rim[1] + uy * d0, 0.0) {
                d0 += EVERY;
            }
            while d1 > d0 && !housechange::over(&spec, rim[0] + ux * d1, rim[1] + uy * d1, 0.0) {
                d1 -= EVERY;
            }
            if d1 - d0 < timber::HOLE_LEAST {
                return None;
            }
            (d0, d1, ((d0 + d1) * 0.5 - off) / lie.out.max(0.05))
        }
    };
    let mid = (d0 + d1) * 0.5;
    let long = (d1 - d0) * 0.5 + HOLE_MORE;
    let strong = (all / timber::HOLE_STRONG).min(1.0);
    let wide = (l.thick(h_mid) + timber::HOLE_WIDE.0 + (timber::HOLE_WIDE.1 - timber::HOLE_WIDE.0) * strong).min(long);
    let hole = RoofHole::new(&spec, rim[0] + ux * mid, rim[1] + uy * mid, ux, uy, long, wide);
    if world.open_roof(&spec, hole) { world.doors.roofs.last().copied() } else { None }
}

// What a log weighs on a house: what it would strike with, of as much of it as is left, lying as it does.
fn weight(l: &Log) -> f64 {
    let one = l.high / l.n as f64;
    let mut long = 0.0;
    for k in 0..l.n {
        if l.has(k) {
            long += if k == l.at { one * l.left } else { one };
        }
    }
    // (length for length of what the whole tree would strike with: its parts weigh as much as it did)
    timber::blow(l.r, l.high, l.rest) * long / l.high
}

// The load of the trees that lie on this house: their weights, as a share of what all its outer walls bear when whole (survival::collapse).
pub fn load_on(world: &World, house: &HouseWalk) -> f64 {
    let mut near: Vec<Obstacle> = Vec::new();
    let mut sum = 0.0;
    for q in world.logs.list.iter() {
        if q.told != logs::LANDED && q.told != logs::THROUGH {
            continue;
        }
        let l = q.as_it_lies();
        if (house.cx - l.x).abs() > house.reach + 2.0 * l.high || (house.cy - l.y).abs() > house.reach + 2.0 * l.high || !crosses(&l, &house.spec) {
            continue;
        }
        if meets(world, house, &l, &mut near).over {
            sum += weight(&l);
        }
    }
    if sum <= 0.0 {
        return 0.0;
    }
    let stuff = ruins::stuff_of(&house.spec).map_or(0.0, breaking::bullets);
    let mut bears = 0.0;
    for k in 0..house.storeys {
        for side in 0..4 {
            for column in house.outer_columns(side, k).iter() {
                for (_cut, window) in column.iter() {
                    bears += if *window { timber::WINDOW_COSTS } else { stuff };
                }
            }
        }
    }
    sum / (collapse::LOAD_SHARE * bears).max(1.0)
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
            // (what has fallen through a roof has done its harm, and lies on the house)
            if world.logs.list[i].told == logs::THROUGH && world.logs.list[i].lies() {
                world.logs.list[i].told = logs::LANDED;
                let l = world.logs.list[i].as_it_lies();
                self.weighs_on(world, &l);
            }
        }
        if !down.is_empty() {
            self.logs_land(world, &down);
        }
        self.breaking.turn = (self.breaking.turn + 1) % world.logs.list.len();
        self.log_leans(world, self.breaking.turn);
    }

    // The house at `s` lies in its rubble, or there is a hole more in its roof: the logs that leaned on it fall on.
    pub(crate) fn logs_come_down(&mut self, world: &mut World, s: &HouseSpec) {
        for i in 0..world.logs.list.len() {
            if crosses(&world.logs.list[i].as_it_lies(), s) {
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
                self.weighs_on(world, &l);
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
            self.weighs_on(world, &l);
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
        let mut spared: Vec<(f64, f64)> = Vec::new(); // the trees that have hit the player: not again as one comes through a roof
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
            if self.log_hits_player(world, &tree) {
                spared.push((l.x, l.y));
            }
            self.log_hits_npcs(world, &tree);
            self.log_hits_zombies(world, &tree);
        }
        for l in landed.iter() {
            if l.post != 0 {
                self.debris.burst(l.point(l.top()), (l.ux, l.uy), 6, 6.0, breaking::LAMP);
                continue;
            }
            self.log_hits_cube(world, l);
            self.log_hits_house(world, l, spared.iter().any(|t| t.0 == l.x && t.1 == l.y));
            self.log_hits_things(world, l);
            self.log_bits(l);
        }
    }

    fn log_hits_player(&mut self, world: &World, tree: &[Log]) -> bool {
        if self.dead {
            return false;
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
        worst > 0.0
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
                    if b.bears_at(p[0], p[1], EVERY) && (lower - b.height(u, v)).abs() < best {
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

    // A house it comes down on (docs/design/destruction.md, "A house takes the blow"): the blow is spent on the outer wall under the trunk, then on
    // the roof along it, which is broken open; then the trunk falls on through the hole and comes to rest on the wall, and lies on the house.
    fn log_hits_house(&mut self, world: &mut World, l: &Log, spared: bool) {
        if !world.houses {
            return;
        }
        // (where it comes to lie, not where its little jump has it in this step)
        let l = &l.at_rest();
        let (slot, k, meet) = match house_met(world, l) {
            Some(m) => m,
            None => return,
        };
        if !meet.over {
            return;
        }
        // (one that broke as it landed struck with all of its length)
        let long = if l.off.long > 0.0 { l.off.long } else { l.top() - l.low() };
        let all = timber::blow(l.thick(l.low()), long, (l.rest - l.off.lean).abs());
        let mut left = all;
        let mut broke = false;
        if let Some(cross) = meet.cross {
            // (the wall is paid first, but never with all of it)
            let share = all * timber::WALL_SHARE;
            let spent = self.breaks_wall(world, slot, k, l, cross, share);
            left = all - share + spent.0;
            broke = spent.1;
        }
        let hole = breaks_roof(world, slot, k, l, meet.cross, left, all);
        if let Some(h) = hole {
            self.under_the_hole(world, slot, k, &h, l, spared);
        }
        if broke || hole.is_some() {
            if let Some(i) = world.logs.list.iter().position(|q| q.x == l.x && q.y == l.y && q.part == l.part) {
                let rest = world.stops_at(&world.logs.list[i].as_it_lies());
                if rest > world.logs.list[i].rest + FALLS_ON {
                    let on = &mut world.logs.list[i];
                    on.falls_on(rest);
                    on.told = logs::THROUGH;
                    on.snaps = 0;
                    world.logs.touch();
                }
            }
        }
        self.weighs_on(world, l);
    }

    // The pieces of the wall under the trunk, those nearest to it first: the one it lies on, the two beside that and the one below, and so on.
    // Each takes what it still bears, until the blow is spent. What is left of it, and whether a piece gave way.
    fn breaks_wall(&mut self, world: &mut World, slot: usize, k: usize, l: &Log, cross: Cross, mut blow: f64) -> (f64, bool) {
        let house = &world.slots[slot].open[k];
        let lot = (house.spec.lcx, house.spec.lcy);
        let stuff = match ruins::stuff_of(&house.spec) {
            Some(s) => s,
            None => return (blow, false),
        };
        let p = l.point(cross.h);
        let under = (p[2] - l.thick(cross.h)).min(house.top() - 2.0);
        let mut storey = 0;
        for n in 0..house.storeys {
            if house.floor_z(n) <= under {
                storey = n;
            }
        }
        let columns = house.outer_columns(cross.side, storey);
        if columns.is_empty() {
            return (blow, false);
        }
        let away = |n: usize| {
            let c = columns[n][0].0;
            (c.lo - cross.u).max(cross.u - c.hi).max(0.0)
        };
        let mut mid = 0;
        for n in 1..columns.len() {
            if away(n) < away(mid) {
                mid = n;
            }
        }
        let first = columns[mid].iter().position(|q| q.0.z0 <= under).unwrap_or(columns[mid].len() - 1);
        // (steps away, rows down, columns to the side)
        let mut order: Vec<(usize, usize, usize, usize, usize)> = Vec::new();
        for c in 0..columns.len() {
            let aside = if c > mid { c - mid } else { mid - c };
            for r in first..columns[c].len() {
                order.push((aside + r - first, r - first, aside, c, r));
            }
        }
        order.sort();
        let mut hits: Vec<(WallHit, f64)> = Vec::new();
        for &(_steps, _down, _aside, c, r) in order.iter() {
            if blow <= 0.0 {
                break;
            }
            let (cut, window) = columns[c][r];
            let had = world.doors.holes_for(lot.0, lot.1).iter().find(|&&(_k, idx)| breakwall::same(&world.doors.holes[idx].cut, &cut)).map_or(1.0, |&(_k, idx)| world.doors.holes[idx].left);
            if had <= 0.0 {
                continue;
            }
            let of = if window { breaking::WINDOW } else { stuff };
            // (the corner holds)
            let corner = if c == 0 || c + 1 == columns.len() { timber::CORNER_HOLDS } else { 1.0 };
            let whole = if window { timber::WINDOW_COSTS } else { breaking::bullets(of) * corner };
            if whole <= 0.0 {
                continue;
            }
            let spent = blow.min(had * whole);
            blow -= spent;
            // (concrete holds)
            if of != breaking::CONCRETE {
                hits.push((WallHit { t: 0.0, slot: slot, house: k, cut: cut, stuff: of }, spent / whole));
            }
        }
        let gave = !hits.is_empty() && self.harm(world, Harmed::Walls(hits, (l.ux, l.uy)), 1.0, By::Tree);
        (blow.max(0.0), gave)
    }

    // Everybody in the top storey under the hole is hit by the trunk, who is by it by what falls with it; and what stands there loses half.
    fn under_the_hole(&mut self, world: &mut World, slot: usize, k: usize, hole: &RoofHole, l: &Log, spared: bool) {
        let house = &world.slots[slot].open[k];
        let spec = house.spec;
        let top = house.storeys - 1;
        let floor = house.floor_z(top);
        let eaves = house.top();
        let from = l.point(l.middle());
        // UNDER_TRUNK: in the outline; UNDER_CROWN: near it
        let where_is = |x: f64, y: f64, z: f64| {
            if z < floor - 10.0 || z >= eaves || !housechange::over(&spec, x, y, 0.0) {
                return CLEAR;
            }
            let (a, f) = to_local(&spec, x, y);
            if hole.covers(a, f, 1.0) {
                return UNDER_TRUNK;
            }
            let (u, v) = hole.along(a, f);
            if u.abs() <= hole.long + timber::NEAR_HOLE && v.abs() <= hole.wide + timber::NEAR_HOLE { UNDER_CROWN } else { CLEAR }
        };

        let p = self.player;
        if !self.dead && !spared && p.on_foot {
            let harm = match where_is(p.x, p.y, p.z) {
                UNDER_TRUNK => timber::UNDER_TRUNK,
                UNDER_CROWN => timber::FALLS_IN,
                _ => 0.0,
            };
            if harm > 0.0 {
                self.hurt_player_by(Blow::Tree, harm, from, false);
            }
        }
        let mut hit: Vec<(u32, f64)> = Vec::new();
        for n in self.npcs.list.iter() {
            let q = n.place();
            if n.dead || n.aloft() {
                continue;
            }
            match where_is(q[0], q[1], q[2]) {
                UNDER_TRUNK => hit.push((n.id, timber::UNDER_TRUNK)),
                UNDER_CROWN => hit.push((n.id, timber::FALLS_IN)),
                _ => {}
            }
        }
        for (id, harm) in hit {
            self.npc_wounded(id, harm, false, 0, from);
        }
        for i in 0..self.foes.list.len() {
            let z = self.foes.list[i];
            if !z.alive() {
                continue;
            }
            let def = foe::def(z.kind);
            let harm = match where_is(z.x, z.y, z.z) {
                UNDER_TRUNK => if z.kind == foe::BRUTE { def.hp * timber::BRUTE_LOSES } else { z.hp + 1.0 },
                UNDER_CROWN => foe::def(foe::WALKER).hp * timber::BRUSHED,
                _ => continue,
            };
            let _ = self.hurt_zombie(world, i, harm, false, from[0], from[1], timber::REELS, 0.0);
        }

        // doors and furniture
        let inside = |x: f64, y: f64| {
            let (a, f) = to_local(&spec, x, y);
            hole.covers(a, f, 1.0)
        };
        let house = &world.slots[slot].open[k];
        let mut doors: Vec<DoorAt> = Vec::new();
        for n in 0..house.doors.len() {
            let d = DoorAt { slot: slot, house: k, n: n };
            let (x, y, _z) = world.door_place(d);
            if house.cuts[house.doors[n].cut].floor == top && inside(x, y) {
                doors.push(d);
            }
        }
        let mut pieces: Vec<PieceHit> = Vec::new();
        if let Some(plan) = housewalk::find_plan(&world.plans, &spec) {
            for (n, piece) in world.plans[plan].pieces.iter().enumerate() {
                let (x, y) = to_world(&spec, house.a0 + piece.x, house.f0 + piece.y);
                if piece.floor == top && piece.state != furnish::REMOVED && made_of(piece.kind).is_some() && inside(x, y) {
                    pieces.push(PieceHit { t: 0.0, slot: slot, house: k, plan: plan, n: n, piece: *piece });
                }
            }
        }
        for d in doors {
            let _ = self.harm(world, Harmed::Door(d, (l.ux, l.uy)), timber::WRECKS, By::Tree);
        }
        for m in pieces {
            let _ = self.harm(world, Harmed::Piece(m, (l.ux, l.uy)), timber::WRECKS, By::Tree);
        }

        // and what the player built and set up there
        let there = |x: f64, y: f64, z: f64| z > floor - 30.0 && z < eaves + 60.0 && inside(x, y);
        let built: Vec<[f64; 3]> = world.blocks.list.iter().rev().map(|b| [b.x, b.y, b.z]).filter(|p| there(p[0], p[1], p[2])).collect();
        for p in built {
            // (one may have come down with another)
            if let Some(i) = world.blocks.list.iter().position(|b| b.x == p[0] && b.y == p[1] && b.z == p[2]) {
                let _ = self.harm(world, Harmed::Block(i), timber::WRECKS, By::Tree);
            }
        }
        for i in (0..world.doors.forts.len()).rev() {
            if i >= world.doors.forts.len() {
                continue; // (one that went with another)
            }
            let f = world.doors.forts[i];
            if f.lot_x == spec.lcx && f.lot_y == spec.lcy && there(f.x, f.y, f.cut.z0) {
                let _ = self.harm(world, Harmed::Fort(i), timber::WRECKS, By::Tree);
            }
        }
        let props: Vec<u32> = self.craft.props.iter().filter(|p| there(p.x, p.y, p.z)).map(|p| p.id).collect();
        for id in props {
            let _ = self.harm(world, Harmed::Crafted(id), timber::WRECKS, By::Tree);
        }
    }

    // The houses this log lies on, or did: each is asked how it stands with it (survive_collapse.rs).
    pub(crate) fn weighs_on(&mut self, world: &World, l: &Log) {
        if !world.houses {
            return;
        }
        for slot in world.slots.iter().filter(|s| s.live) {
            for h in slot.open.iter() {
                if (h.cx - l.x).abs() <= h.reach + 2.0 * l.high && (h.cy - l.y).abs() <= h.reach + 2.0 * l.high && crosses(l, &h.spec) {
                    self.collapse.lost(h.spec.lcx, h.spec.lcy);
                }
            }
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
            if !l.burnt && l.has(l.length_at(h)) {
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
        let end = if hangs_beyond(world, &l, k) { l.end } else { k + 1 };
        let go: Vec<u8> = (k..end).filter(|&j| l.has(j)).collect();
        let left = (if l.at == k { l.left } else { 1.0 }) - part / (go.len() as f64);
        world.logs.list[m.log].at = k;
        world.logs.list[m.log].left = if left > 1.0e-6 { left } else { 0.0 };
        if left > 1.0e-6 {
            self.debris.burst(at, way, 2, 4.0, stuff);
            self.tell(stuff, left, false);
            return;
        }
        for &j in go.iter() {
            let (h0, h1) = l.ends(j);
            self.debris.burst(l.point((h0 + h1) * 0.5), way, 6, (h1 - h0) * 0.3, stuff);
        }
        let (h0, h1) = l.ends(k);
        let p = l.point((h0 + h1) * 0.5);
        self.event(EventKind::Breaks, p[0], p[1], p[2], stuff as f64);
        self.tell(stuff, 0.0, false);
        let to = (self.player.x, self.player.y);
        self.lengths_go(world, m.log, &go, to, OFF);
    }

    // These lengths of log `i` go, and leave their wood `off` beside it, on the side of `to`. What is left of the tree may not be held up any more, and
    // falls on. (A part of which nothing is left goes out of the list.)
    pub(crate) fn lengths_go(&mut self, world: &mut World, i: usize, go: &[u8], to: (f64, f64), off: f64) {
        let l = world.logs.list[i].as_it_lies();
        self.weighs_on(world, &l);
        for &j in go.iter() {
            world.logs.list[i].gone |= 1 << (j as u16);
            let (h0, h1) = l.ends(j);
            let mid = (h0 + h1) * 0.5;
            let p = l.point(mid);
            let (mut sx, mut sy) = (-l.uy, l.ux);
            if (to.0 - p[0]) * sx + (to.1 - p[1]) * sy < 0.0 {
                sx = -sx;
                sy = -sy;
            }
            let off = l.thick(mid) + off;
            let (x, y) = (p[0] + sx * off, p[1] + sy * off);
            let lies = world.stand(x, y, world.footing(x, y));
            // (a black log is charcoal through: nothing of it is wood)
            if l.post != 0 {
                self.drop_stack(Stack { item: item::SCRAP, count: 1 }, x, y, lies);
            } else if !l.burnt {
                self.drop_stack(Stack { item: item::WOOD, count: timber::wood(j, l.n, l.r, l.crown / l.high) }, x, y, lies);
            }
            self.breaking.broken += 1;
        }
        world.logs.touch();
        // (the stump stays)
        if l.part > 0 && world.logs.list[i].is_stump() {
            world.logs.list.remove(i);
            world.logs.touch();
        }
        for i in 0..world.logs.list.len() {
            let q = world.logs.list[i];
            if q.x == l.x && q.y == l.y {
                self.log_leans(world, i);
            }
        }
    }
}
