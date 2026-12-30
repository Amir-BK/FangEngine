// survive_sill - zombies that climb through a window: in to somebody in the house, or out after one who has left it. It takes them very
// long, one at a time, and whoever stands there may beat on them or shove them out again; so a window left as it is is a way in, and one
// that is boarded up (survive_fortify.rs) has to be broken open first. They take it when the nearest door is farther, or harder: `route`
// (survive_foes.rs) asks `sill_toll` and `door_toll`. Brutes do not fit through. Ours, not ZombieGame's.

use fang::math::atan2;
use survival::door;
use survival::siege::{BEAT, CLIMB};
use survival::structure::{BAR, PATCH};
use worldgen::civic;

use crate::doors::DoorAt;
use crate::housewalk::{to_local, to_world, Cut, HouseWalk};
use crate::obstacle::Obstacle;
use crate::survive_fortify::Fort;
use crate::survive::{EventKind, Step, Survival};
use crate::survive_foes::{Zombie, GROUNDED, THROUGH};
use crate::world::World;

pub const TAKES: f64 = 8.0; // seconds from the ground on one side to the floor on the other, whoever climbs
const UP: f64 = 0.55; // the share of it in which it pulls itself up to the sill,
const OVER: f64 = 0.8; // and at which it is over it
pub(crate) const REACH_UP: f64 = 78.0; // a sill this high over its feet is the highest one gets hold of
const WIDE: f64 = 24.0; // the least a window has to be,
const HIGH: f64 = 18.0; // each way
const LANDS: [f64; 3] = [2.0, 10.0, 20.0]; // clear of the wall, the first that is free
const CLEAR: f64 = 8.0; // from the wall's face to the feet of one that lies over the sill
const PRONE: f64 = 1.25; // radians it leans there: the hole is lower than one stands
const TOUCH: f64 = 6.0; // this near the wall counts as at it,
const AHEAD: f64 = 0.5; // if the window is ahead (the cosine)
const SIDE: f64 = 4.0; // so far beside the frame one still gets hold of it

// One climb: from where to where, over which sill.
#[derive(Clone, Copy)]
pub struct Sill {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub near: [f64; 2], // before the wall and behind it
    pub far: [f64; 2],
    pub lip: f64, // the height of the sill
    pub t: f64,   // seconds of the climb
}

impl Sill {
    pub fn none() -> Sill {
        Sill { from: [0.0; 3], to: [0.0; 3], near: [0.0; 2], far: [0.0; 2], lip: 0.0, t: 0.0 }
    }

    // Where the feet are.
    fn place(&self) -> [f64; 3] {
        let p = (self.t / TAKES).max(0.0).min(1.0);
        let mix = |a: f64, b: f64, u: f64| a + (b - a) * u;
        if p < UP {
            let u = p / UP;
            [mix(self.from[0], self.near[0], u), mix(self.from[1], self.near[1], u), mix(self.from[2], self.lip, u)]
        } else if p < OVER {
            let u = (p - UP) / (OVER - UP);
            [mix(self.near[0], self.far[0], u), mix(self.near[1], self.far[1], u), self.lip]
        } else {
            let u = (p - OVER) / (1.0 - OVER);
            [mix(self.far[0], self.to[0], u), mix(self.far[1], self.to[1], u), mix(self.lip, self.to[2], u * u)]
        }
    }

    // How far it leans forwards: it lies down over the sill, and gets up again behind it.
    pub fn lean(&self) -> f32 {
        let p = (self.t / TAKES).max(0.0).min(1.0);
        let down = ((p - UP * 0.55) / (UP * 0.45)).max(0.0).min(1.0);
        let up = ((1.0 - p) / (1.0 - OVER)).max(0.0).min(1.0);
        (PRONE * down.min(up)) as f32
    }

    // Is it still on the side it came from?
    fn hangs(&self) -> bool {
        self.t < TAKES * UP
    }

    fn middle(&self) -> [f64; 2] {
        [(self.near[0] + self.far[0]) * 0.5, (self.near[1] + self.far[1]) * 0.5]
    }
}

impl Zombie {
    pub fn in_window(&self) -> bool {
        self.rung == THROUGH
    }

    // It loses its hold, of a ladder where it is; at a window it is back on the side it came from.
    pub fn let_go(&mut self) {
        if self.in_window() {
            self.x = self.sill.from[0];
            self.y = self.sill.from[1];
            self.z = self.sill.from[2];
        }
        if self.climbs() || self.in_window() {
            self.rung = GROUNDED;
        }
    }
}

// Is it a window that one of them could get through at all? (Before those on a police station's ground floor there are bars.)
pub(crate) fn fits(h: &HouseWalk, c: &Cut) -> bool {
    !c.door && c.side >= 0 && c.floor == 0 && h.spec.civic != civic::POLICE && c.hi - c.lo >= WIDE && c.z1 - c.z0 >= HIGH
}

// Is it boards over window `c`, on one of its faces, or a patch in the hole `c`, of house `h`? A plan stops nobody.
fn covers(f: &Fort, h: &HouseWalk, c: &Cut) -> bool {
    if f.stage == 0 || f.kind == BAR || f.lot_x != h.spec.lcx || f.lot_y != h.spec.lcy {
        return false;
    }
    // (a hole one walks through is of several pieces, and one patch closes it)
    let mid = (f.cut.lo + f.cut.hi) * 0.5;
    let part = f.kind == PATCH && f.cut.floor == c.floor && f.cut.side == c.side && mid > c.lo && mid < c.hi;
    part || crate::breakwall::same(&f.cut, c)
}

impl World {
    // What the boards over a window, on both its faces, or the patches in a hole still bear.
    pub(crate) fn boards_bear(&self, h: &HouseWalk, c: &Cut) -> f64 {
        let mut sum = 0.0;
        for f in self.doors.forts.iter() {
            if covers(f, h, c) {
                sum += f.hp;
            }
        }
        sum
    }

    // The boards over window `c`, or the patch in the hole `c`, of those on its two faces the one nearest (x, y): its number.
    pub(crate) fn boards_at(&self, h: &HouseWalk, c: &Cut, x: f64, y: f64) -> Option<u32> {
        let mut near = 1.0e12;
        let mut found = None;
        for f in self.doors.forts.iter() {
            let d = (f.x - x).abs() + (f.y - y).abs();
            if covers(f, h, c) && d < near {
                near = d;
                found = Some(f.id);
            }
        }
        found
    }

    // The climb through window `c` for a body of radius r, `leaving` the house or coming in; `u`: where along the wall. None if there is
    // no getting up to it, or nowhere to come down (a wardrobe behind it is as good as boards).
    fn sill_of(&self, h: &HouseWalk, c: &Cut, leaving: bool, u: f64, r: f64, scratch: &mut Vec<Obstacle>) -> Option<Sill> {
        if !fits(h, c) {
            return None;
        }
        let low_out = c.side == 0 || c.side == 2;
        let forth = if low_out == leaving { -1.0 } else { 1.0 }; // the way it goes across the wall
        let (first, second) = if forth > 0.0 { (c.t0, c.t1) } else { (c.t1, c.t0) };
        let half = r.min((c.hi - c.lo) * 0.5);
        let u = u.max(c.lo + half).min(c.hi - half);
        let at = |v: f64| if c.along_i { to_world(&h.spec, u, v) } else { to_world(&h.spec, v, u) };
        let floor = h.floor_z(0);
        let a = at(first - forth * (r + 1.0));
        let za = if leaving { floor } else { self.footing(a.0, a.1) };
        if c.z0 - za > REACH_UP {
            return None;
        }
        for n in 0..LANDS.len() {
            let b = at(second + forth * (r + LANDS[n]));
            let zb = if leaving { self.footing(b.0, b.1) } else { floor };
            let (mut x, mut y) = b;
            if zb > c.z0 + 1.0 || self.collide_circle(&mut x, &mut y, r, zb, scratch) {
                continue;
            }
            let (near, far) = (at(first - forth * CLEAR), at(second + forth * CLEAR));
            return Some(Sill { from: [a.0, a.1, za], to: [b.0, b.1, zb], near: [near.0, near.1], far: [far.0, far.1], lip: c.z0.max(za).max(zb), t: 0.0 });
        }
        None
    }

    // What getting through window `c` costs one of them, as so many units of way more, and where it comes down; None if nobody gets
    // through.
    pub fn sill_toll(&self, h: &HouseWalk, c: &Cut, leaving: bool, r: f64, scratch: &mut Vec<Obstacle>) -> Option<(f64, [f64; 3])> {
        let s = self.sill_of(h, c, leaving, (c.lo + c.hi) * 0.5, r, scratch)?;
        Some((CLIMB + BEAT * self.boards_bear(h, c), s.to))
    }

    // The same of the outer doorway or the broken hole `c` of house `k` in `slot`: nothing if it stands open.
    pub fn door_toll(&self, slot: usize, k: usize, c: &Cut) -> f64 {
        BEAT * self.door_bears(slot, k, c).0
    }

    // What is in the way there still bears, and the door there if it is shut.
    pub(crate) fn door_bears(&self, slot: usize, k: usize, c: &Cut) -> (f64, Option<usize>) {
        let h = &self.slots[slot].open[k];
        for n in 0..h.doors.len() {
            if h.shut_block(n).is_some() && crate::breakwall::same(&h.cuts[h.doors[n].cut], c) {
                return (self.door_holds(DoorAt { slot: slot, house: k, n: n }).0, Some(n));
            }
        }
        (self.boards_bear(h, c), None)
    }

    // What stands in the way of a door bears: the door itself, or the boards where it was.
    pub fn door_bears_all(&self, at: DoorAt) -> f64 {
        let h = &self.slots[at.slot].open[at.house];
        self.door_bears(at.slot, at.house, &h.cuts[h.doors[at.n].cut]).0
    }

    // The climb before one of radius r at (x, y), feet at z, that wants to go along the unit vector (dx, dy) and is held by the wall under
    // a window: out of the house it is in, or into `goal`, the one where its quarry is, and into no other that is only in its way. Not where
    // there are boards: those it beats on.
    pub fn sill_ahead(&self, p: [f64; 3], r: f64, dx: f64, dy: f64, goal: Option<(usize, usize)>, scratch: &mut Vec<Obstacle>) -> Option<Sill> {
        let cx = (p[0] / 1000.0).floor() as i32;
        let cy = (p[1] / 1000.0).floor() as i32;
        for k in 0..9 {
            let slot = match self.get(cx + k % 3 - 1, cy + k / 3 - 1) {
                Some(i) => i,
                None => continue,
            };
            for (n, h) in self.slots[slot].open.iter().enumerate() {
                if (h.cx - p[0]).abs() > h.reach || (h.cy - p[1]).abs() > h.reach {
                    continue;
                }
                let (a, f) = to_local(&h.spec, p[0], p[1]);
                let da = -h.spec.fy * dx + h.spec.fx * dy;
                let df = h.spec.fx * dx + h.spec.fy * dy;
                for c in h.cuts.iter() {
                    if !fits(h, c) {
                        continue;
                    }
                    let (u, v, dv) = if c.along_i { (a, f, df) } else { (f, a, da) };
                    if u < c.lo - SIDE || u > c.hi + SIDE || dv.abs() < AHEAD {
                        continue;
                    }
                    let gap = if dv > 0.0 { c.t0 - v } else { v - c.t1 };
                    let leaving = (dv < 0.0) == (c.side == 0 || c.side == 2);
                    // (inside, a low chest of drawers may stand under the window: it goes over that, as it does coming in)
                    let touch = if leaving { LANDS[2] + 2.0 } else { TOUCH };
                    if gap < 0.0 || gap > r + touch || self.boards_bear(h, c) > 0.0 {
                        continue;
                    }
                    // (not from another storey, nor from the ground far under it)
                    if leaving && (p[2] - h.floor_z(0)).abs() > 30.0 || !leaving && goal != Some((slot, n)) {
                        continue;
                    }
                    // (where it stands, or by the middle, where the way was found free)
                    let climb = match self.sill_of(h, c, leaving, u, r, scratch) {
                        Some(s) => Some(s),
                        None => self.sill_of(h, c, leaving, (c.lo + c.hi) * 0.5, r, scratch),
                    };
                    if let Some(mut s) = climb {
                        if (s.from[2] - p[2]).abs() < 30.0 {
                            s.from = p;
                            return Some(s);
                        }
                    }
                }
            }
        }
        None
    }

    // Has the window been boarded up before whoever is climbing got into it?
    fn sill_shut(&self, s: &Sill) -> bool {
        let m = s.middle();
        self.doors.forts.iter().any(|f| f.stage > 0 && f.kind != BAR && (f.x - m[0]).abs() + (f.y - m[1]).abs() < 30.0 && f.cut.floor == 0 && (f.z - s.lip).abs() < 60.0)
    }
}

impl Survival {
    // Zombie `i` stands before a window that it may take: it does, unless another is in it. It counts as busy there either way.
    pub fn foe_takes_sill(&mut self, i: usize, z: &mut Zombie, s: Sill) {
        let m = s.middle();
        for j in 0..self.foes.list.len() {
            let o = &self.foes.list[j];
            if j != i && o.alive() && o.in_window() {
                let n = o.sill.middle();
                if (n[0] - m[0]).abs() + (n[1] - m[1]).abs() < 40.0 {
                    return;
                }
            }
        }
        z.sill = s;
        z.rung = THROUGH;
        z.way_t = 0.0;
        z.stuck = 0.0;
        z.idle = 0.0;
        self.event(EventKind::Climbs, z.x, z.y, z.z, z.kind as f64);
    }

    // The step of one in a window. A blow makes it reel, and it stays where it is so long; it bites nobody from there.
    pub fn foe_through(&mut self, s: &Step, world: &World, z: &mut Zombie) {
        if z.sill.hangs() && world.sill_shut(&z.sill) {
            z.let_go();
            return;
        }
        z.sill.t += s.dt;
        z.sees = false;
        let p = z.sill.place();
        z.x = p[0];
        z.y = p[1];
        z.z = p[2];
        z.yaw = atan2(-(z.sill.to[0] - z.sill.from[0]) as f32, -(z.sill.to[1] - z.sill.from[1]) as f32);
        z.legs(s.dt as f32, 0.0);
        z.hunt = z.hunt.max(1.0);
        z.anchor_x = z.x;
        z.anchor_y = z.y;
        if z.sill.t >= TAKES {
            z.rung = GROUNDED;
            z.pathed = true;
            // (who has just got up from the floor needs a moment)
            z.ready = z.ready.max(door::BASH_DELAY);
        }
    }
}
