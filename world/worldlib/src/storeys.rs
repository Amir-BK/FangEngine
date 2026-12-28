// storeys - a house of one's own above its first floor (docs/design/player-building.md, tier 1A): floors that lie on its walls, the stairs up to
// them, and pitched roofs. What holds what up, and what comes down when that is gone; which of what lies overhead closes a room, so that one
// is indoors there and it does not rain in; how high the corners of a roof are; and where the next such piece goes. The rules are
// survival::framing's, the pieces stand among the blocks (blocks.rs), and survive_raise.rs builds them.

use survival::building::{REACH, SIDE};
use survival::framing::{self, DECK, DOORWAY, FLIGHT, FLOOR, HIGH, RIDGE, RISE, ROOF, SPREAD, STOREY, STOREYS};

use crate::blocks::{Blocks, Built, EAST, NORTH, SOUTH, WEST};
use crate::housewalk::STEP_UP;
use crate::survive_raise::{blank, edge, gap, kept_in, Grid};
use crate::world::World;

const HALF: f64 = SIDE * 0.5;
const ALOFT: f64 = 40.0; // what stands on nothing and is so much higher than the ground is held by what is under it
const LONGEST: f64 = 160.0; // stilts (survive_raise.rs)
const ROOM: usize = 1600; // cells: what is bigger is no room
const UPWARD: f64 = 0.04; // the look, up for each unit ahead, from which it is the walls' tops that are meant,
const HIGHEST: f64 = 0.28; // and about as steep as it gets
const AHEAD: f64 = 70.0; // where one means who looks neither up nor down
const SIDES: [(f64, f64); 4] = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];

fn kind_of(b: &Built) -> u8 {
    framing::kind_of(b.kind)
}

// The nearest of these to (x, y).
fn nearest(all: &Vec<Built>, x: f64, y: f64, what: &dyn Fn(&Built) -> bool) -> Option<Built> {
    let mut best = 1.0e9;
    let mut found = None;
    for b in all.iter().filter(|b| what(b)) {
        let far = gap(b, x, y);
        if far < best {
            best = far;
            found = Some(*b);
        }
    }
    found
}

// The way a flight goes up, on its own axes.
fn way_up(b: &Built) -> (f64, f64) {
    match b.turn {
        EAST => (1.0, 0.0),
        NORTH => (0.0, 1.0),
        WEST => (-1.0, 0.0),
        _ => (0.0, -1.0),
    }
}

// Is it the upper half of the stairs of a storey? (It is closed down to the floor.)
pub fn upper(b: &Built) -> bool {
    b.flight() && b.foot < b.z - 1.0
}

// The other half of the same stairs.
pub fn other_half(b: &Built) -> Built {
    let (u, v) = way_up(b);
    let by = if upper(b) { -SIDE } else { SIDE };
    let mut o = *b;
    let p = b.world(u * by, v * by);
    o.x = p.0;
    o.y = p.1;
    if upper(b) {
        o.z = b.foot;
    } else {
        o.z = b.z + RISE;
        o.foot = b.z;
    }
    o
}

// Where nothing may stand upright but the frame of a door: before the stairs, between their halves, and where one comes off them.
fn passage(b: &Built) -> [[f64; 3]; 3] {
    let low = if upper(b) { other_half(b) } else { *b };
    let (u, v) = way_up(&low);
    let at = |by: f64, z: f64| -> [f64; 3] {
        let p = low.world(u * by, v * by);
        [p.0, p.1, z]
    };
    [at(-HALF, low.z), at(HALF, low.z), at(HALF + SIDE, low.z + STOREY)]
}

impl Blocks {
    // The piece of a house with its middle there that is one of these.
    fn frame_there(&self, x: f64, y: f64, z: f64, without: &[usize], what: &dyn Fn(&Built) -> bool) -> Option<Built> {
        for i in self.pick(x, x, y, y) {
            let b = &self.list[i];
            if b.framed() && !without.contains(&i) && (b.x - x).abs() < 1.0 && (b.y - y).abs() < 1.0 && (b.z - z).abs() < 1.0 && what(b) {
                return Some(*b);
            }
        }
        None
    }

    // The same with those that are planned.
    fn frame_or_plan(&self, x: f64, y: f64, z: f64, planned: bool, without: &[usize], what: &dyn Fn(&Built) -> bool) -> Option<Built> {
        let found = self.frame_there(x, y, z, without, what);
        if found.is_some() || !planned {
            return found;
        }
        self.plans.iter().map(|p| p.b).find(|b| framing::stage_of(b.kind) == 1 && (b.x - x).abs() < 1.0 && (b.y - y).abs() < 1.0 && (b.z - z).abs() < 1.0 && what(b))
    }

    // What lies nearest over (x, y, z).
    fn over(&self, x: f64, y: f64, z: f64) -> Option<usize> {
        if !self.roofed {
            return None;
        }
        let mut best = 1.0e9;
        let mut found = None;
        for i in self.pick(x, x, y, y) {
            let b = &self.list[i];
            if b.z < best && b.z > z && b.roofs() && b.has(x, y) {
                best = b.z;
                found = Some(i);
            }
        }
        found
    }

    // Is there a roof or a floor of a house of one's own over (x, y, z)?
    pub fn covered(&self, x: f64, y: f64, z: f64) -> bool {
        self.over(x, y, z).is_some()
    }

    // And is that a room, with walls all round?
    pub fn indoors(&self, x: f64, y: f64, z: f64) -> bool {
        self.over(x, y, z).map(|i| self.inner.get(i).copied().unwrap_or(false)).unwrap_or(false)
    }

    // Does piece `i` lie over a room? And which piece lies over the room that (x, y, z) is in?
    pub fn over_room(&self, i: usize) -> bool {
        self.inner.get(i).copied().unwrap_or(false)
    }

    pub fn room_over(&self, x: f64, y: f64, z: f64) -> Option<usize> {
        self.over(x, y, z).filter(|i| self.over_room(*i))
    }

    // After a change: how high the corners of the roofs are, and what lies over rooms.
    pub fn settle(&mut self) {
        if !self.stale {
            return;
        }
        self.stale = false;
        self.inner.clear();
        if !self.roofed {
            return;
        }
        let mut changed = self.crown();
        for i in 0..self.list.len() {
            let b = self.list[i];
            if b.framed() && kind_of(&b) == ROOF {
                let hid = b.gable_corners().unwrap_or_else(|| {
                    let mut hid = 0;
                    for (k, (u, v)) in [(-HALF, -HALF), (HALF, -HALF), (HALF, HALF), (-HALF, HALF)].iter().enumerate() {
                        hid |= self.inside_by(&b, *u, *v) << (2 * k);
                    }
                    hid
                });
                changed = changed || hid != b.hid;
                self.list[i].hid = hid;
            }
        }
        let mut known: Vec<Option<bool>> = vec![None; self.list.len()];
        for i in 0..self.list.len() {
            if self.list[i].roofs() && known[i].is_none() {
                self.look_round(i, &mut known);
            }
        }
        self.inner = known.iter().map(|k| k.unwrap_or(false)).collect();
        if changed {
            self.stamp = self.stamp.wrapping_add(1);
        }
    }

    // How many tiles a corner of a roof is in from its edge.
    fn inside_by(&self, b: &Built, u: f64, v: f64) -> u8 {
        for n in 0..RIDGE as i32 {
            // the ring of tiles that is n + 1 off
            for i in -(n + 1)..(n + 1) {
                for j in -(n + 1)..(n + 1) {
                    if i != -(n + 1) && i != n && j != -(n + 1) && j != n {
                        continue;
                    }
                    let p = b.world(u + SIDE * ((i as f64) + 0.5), v + SIDE * ((j as f64) + 0.5));
                    if self.frame_there(p.0, p.1, b.z, &[], &|o| kind_of(o) == ROOF).is_none() {
                        return n as u8;
                    }
                }
            }
        }
        RIDGE
    }

    // Goes from under piece `i` to wherever no wall, floor or roof is in the way: is that a room, or does one get out into the open? The
    // answer is that of all that lies over it.
    fn look_round(&self, i: usize, known: &mut Vec<Option<bool>>) {
        let b = self.list[i];
        let level = |k: i32| b.z - HIGH + STOREY * (k as f64);
        let mut seen: Vec<(i32, i32, i32)> = vec![(0, 0, 0)];
        let mut over: Vec<usize> = Vec::new();
        let mut shut = true;
        let mut n = 0;
        while n < seen.len() && shut {
            let (cu, cv, k) = seen[n];
            n += 1;
            let on = |c: (i32, i32, i32), seen: &mut Vec<(i32, i32, i32)>| {
                if !seen.contains(&c) {
                    seen.push(c);
                }
            };
            let (mu, mv) = (SIDE * (cu as f64), SIDE * (cv as f64));
            let p = b.world(mu, mv);
            let z = level(k);
            // up
            match self.pick(p.0, p.0, p.1, p.1).into_iter().find(|j| {
                let o = &self.list[*j];
                o.framed() && framing::covers(kind_of(o)) && (o.x - p.0).abs() < 1.0 && (o.y - p.1).abs() < 1.0 && (o.z - z - HIGH).abs() < 1.0
            }) {
                Some(j) => over.push(j),
                None if k > STOREYS as i32 => shut = false,
                None => on((cu, cv, k + 1), &mut seen),
            }
            // down: through the hole over the stairs
            if self.frame_there(p.0, p.1, z - DECK, &[], &|o| kind_of(o) == FLOOR).is_none() && k > -(STOREYS as i32) {
                let under = self.frame_there(p.0, p.1, z - STOREY - DECK, &[], &|o| kind_of(o) == FLOOR).is_some();
                if under || self.frame_there(p.0, p.1, z - STOREY + RISE, &[], &|o| o.flight()).is_some() {
                    on((cu, cv, k - 1), &mut seen);
                }
            }
            for (du, dv) in SIDES.iter() {
                let e = b.world(mu + du * HALF, mv + dv * HALF);
                if self.frame_there(e.0, e.1, z, &[], &|o| framing::closes(o.kind)).is_none() {
                    on((cu + *du as i32, cv + *dv as i32, k), &mut seen);
                }
            }
            shut = shut && seen.len() < ROOM;
        }
        known[i] = Some(shut);
        for j in over {
            // (what lies over the open was perhaps not reached from everywhere: it is looked at again from there)
            if shut {
                known[j] = Some(true);
            }
        }
    }
}

impl World {
    // Is it held up by what is under it, and not by the ground?
    fn aloft(&self, b: &Built) -> bool {
        b.foot > b.z - 0.5 && b.z - self.footing(b.x, b.y) > ALOFT
    }

    // Does something hold this piece up? `planned`: what is only planned counts too; `without`: as if that piece were gone.
    pub fn borne(&self, b: &Built, planned: bool, without: Option<usize>) -> bool {
        match without {
            Some(i) => self.borne_but(b, planned, &[i]),
            None => self.borne_but(b, planned, &[]),
        }
    }

    // The same as if all of these were gone.
    pub fn borne_but(&self, b: &Built, planned: bool, without: &[usize]) -> bool {
        let kind = kind_of(b);
        let floor_at = |x: f64, y: f64, z: f64| self.blocks.frame_or_plan(x, y, z - DECK, planned, without, &|o| kind_of(o) == FLOOR).is_some();
        if kind == FLIGHT {
            if upper(b) {
                let o = other_half(b);
                return self.blocks.frame_or_plan(o.x, o.y, o.z, planned, without, &|q| q.flight() && !upper(q)).is_some();
            }
            return floor_at(b.x, b.y, b.z);
        }
        if kind != ROOF && !self.aloft(b) {
            return true;
        }
        if framing::upright(kind) {
            let (p, q) = (b.world(0.0, HALF), b.world(0.0, -HALF));
            // (beside the stairs there is no floor: there it goes on from the wall under it)
            return floor_at(p.0, p.1, b.z) || floor_at(q.0, q.1, b.z) || self.blocks.frame_or_plan(b.x, b.y, b.z - STOREY, planned, without, &|o| framing::upright(kind_of(o))).is_some();
        }
        // from tile to tile, as far as it reaches, to one that lies on a wall
        let mut seen: Vec<(i32, i32)> = vec![(0, 0)];
        let mut from = 0;
        for far in 0..(SPREAD + 1) {
            let till = seen.len();
            for n in from..till {
                let (u, v) = (SIDE * (seen[n].0 as f64), SIDE * (seen[n].1 as f64));
                for (du, dv) in SIDES.iter() {
                    let e = b.world(u + du * HALF, v + dv * HALF);
                    if self.blocks.frame_or_plan(e.0, e.1, b.z - HIGH, planned, without, &|o| framing::upright(kind_of(o))).is_some() {
                        return true;
                    }
                    let c = (seen[n].0 + *du as i32, seen[n].1 + *dv as i32);
                    let p = b.world(SIDE * (c.0 as f64), SIDE * (c.1 as f64));
                    if far < SPREAD && !seen.contains(&c) && self.blocks.frame_or_plan(p.0, p.1, b.z, planned, without, &|o| framing::covers(kind_of(o))).is_some() {
                        seen.push(c);
                    }
                }
            }
            from = till;
        }
        false
    }

    // Would something come down with piece `i`?
    pub fn carries(&self, i: usize) -> bool {
        let b = self.blocks.list[i];
        let far = SIDE * ((SPREAD as f64) + 1.5);
        self.blocks.pick(b.x - far, b.x + far, b.y - far, b.y + far).into_iter().any(|j| {
            let o = &self.blocks.list[j];
            j != i && o.framed() && o.z > b.z && !self.borne(o, false, Some(i)) && self.borne(o, false, None)
        })
    }

    // The pieces that nothing holds up any more.
    pub fn unborne(&self) -> Vec<Built> {
        self.blocks.list.iter().filter(|b| b.framed() && !self.borne(b, false, None)).copied().collect()
    }

    // The walls that hold up what lies at the height z round (x, y), by their numbers.
    pub fn props(&self, x: f64, y: f64, z: f64) -> Vec<usize> {
        let far = SIDE * ((SPREAD as f64) + 1.0);
        self.blocks.pick(x - far, x + far, y - far, y + far).into_iter().filter(|i| {
            let b = &self.blocks.list[*i];
            b.framed() && framing::upright(kind_of(b)) && (b.top() - z).abs() < 1.0 && gap(b, x, y) < far
        }).collect()
    }

    // The walls under whoever stands at p, up in a house of one's own: those of every storey down to the ground.
    pub fn props_of(&self, p: [f64; 3]) -> Vec<usize> {
        let mut out = Vec::new();
        if let Some(b) = self.blocks.under_foot(p[0], p[1], p[2]) {
            // (stairs stand on the floor that is under them)
            let z = if b.flight() { b.foot.min(b.z) - DECK } else { b.z };
            for k in 0..(STOREYS as i32 + 1) {
                out.append(&mut self.props(p[0], p[1], z - STOREY * (k as f64)));
            }
        }
        out
    }

    // Can one go straight from p to q at the height z without falling off a floor that is up on walls, or down its stairs?
    pub fn unbroken(&self, p: (f64, f64), q: (f64, f64), z: f64) -> bool {
        const EACH: f64 = 5.0;
        if !self.blocks.roofed || z - self.footing(p.0, p.1) < ALOFT {
            return true;
        }
        let far = ((q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1)).sqrt();
        let steps = (far / EACH).ceil() as i32;
        let on_stairs = |x: f64, y: f64, z: f64| self.blocks.flight_at(x, y, z).is_some();
        let leaves = on_stairs(p.0, p.1, self.stand(p.0, p.1, z)); // who is on them already gets off
        for n in 1..(steps + 1) {
            let t = (n as f64) / (steps as f64);
            let (x, y) = (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
            let on = self.stand(x, y, z);
            // (nor over a corner of their head, from which one would be sent back up)
            if z - on > STEP_UP * 0.5 || (!leaves && on_stairs(x, y, on)) {
                return false;
            }
        }
        true
    }

    // Is (x, y, z) out of the rain: in a house, or under a roof or a floor of one's own?
    pub fn sheltered(&self, x: f64, y: f64, z: f64) -> bool {
        self.blocks.covered(x, y, z) || self.indoors(x, y, z)
    }

    // What of the house itself is against a piece there; "" if nothing is.
    pub fn storeys_against(&self, b: &Built) -> &'static str {
        let kind = kind_of(b);
        if b.z - self.footing(b.x, b.y) > STOREY * (STOREYS as f64) + LONGEST {
            return "too high over the ground";
        }
        let flights = |o: &Built| o.flight();
        if framing::covers(kind) {
            // (over either half)
            for z in [b.z - HIGH, b.z - HIGH + RISE] {
                if self.blocks.frame_or_plan(b.x, b.y, z, true, &[], &flights).is_some() {
                    return "the stairs come up there";
                }
            }
        }
        if kind == FLIGHT {
            let low = if upper(b) { b.foot } else { b.z };
            if self.blocks.frame_or_plan(b.x, b.y, low + HIGH, true, &[], &|o| framing::covers(kind_of(o))).is_some() {
                return "take up the floor above first";
            }
            for p in passage(b).iter() {
                if self.blocks.frame_or_plan(p[0], p[1], p[2], true, &[], &|o| framing::upright(kind_of(o)) && kind_of(o) != DOORWAY).is_some() {
                    return "a wall is in the way of the stairs";
                }
            }
            if !upper(b) && !self.comes_up(b) {
                return "they need one more tile to come up on";
            }
        } else if framing::upright(kind) && kind != DOORWAY {
            let far = SIDE * 2.0;
            let near = self.blocks.pick(b.x - far, b.x + far, b.y - far, b.y + far).into_iter().map(|i| self.blocks.list[i]);
            for f in near.chain(self.blocks.plans.iter().map(|p| p.b)).filter(|o| o.flight()) {
                if passage(&f).iter().any(|p| (p[0] - b.x).abs() < 1.0 && (p[1] - b.y).abs() < 1.0 && (p[2] - b.z).abs() < 1.0) {
                    return "the stairs go through there";
                }
            }
        }
        // (the upper half of stairs is planned with the lower one)
        if !upper(b) && !self.borne(b, true, None) {
            return if framing::covers(kind) { "no wall near enough to hold it up" } else { "it needs a floor to stand on" };
        }
        ""
    }

    // The floor tile that one comes up on from these stairs, whose lower half b is.
    pub fn landing(&self, b: &Built) -> Built {
        let (u, v) = way_up(b);
        let q = b.world(u * SIDE * 2.0, v * SIDE * 2.0);
        let mut o = blank(FLOOR);
        o.x = q.0;
        o.y = q.1;
        o.ux = b.ux;
        o.uy = b.uy;
        o.z = b.z + HIGH;
        o.foot = o.z;
        o.over = true;
        o
    }

    // Is there something where one comes up these stairs, or a floor under that place, so that there may be? Else they end in the air.
    fn comes_up(&self, b: &Built) -> bool {
        let o = self.landing(b);
        let top = [o.x, o.y, b.z + STOREY];
        let level = |o: &Built| framing::covers(kind_of(o)) && (o.x - top[0]).abs() < HALF && (o.y - top[1]).abs() < HALF && o.top() < top[2] + STEP_UP && o.top() > top[2] - STOREY - STEP_UP;
        let far = SIDE * 2.0;
        self.blocks.pick(top[0] - far, top[0] + far, top[1] - far, top[1] + far).into_iter().any(|i| self.blocks.list[i].framed() && level(&self.blocks.list[i])) || self.blocks.plans.iter().any(|p| level(&p.b))
    }

    // Has the ground under this piece no say in where it goes?
    pub(crate) fn over_ground(&self, b: &Built) -> bool {
        kind_of(b) == ROOF || kind_of(b) == FLIGHT || self.aloft(b)
    }

    // The floor somebody at (x, y, z) stands on.
    fn floor_of(&self, all: &Vec<Built>, x: f64, y: f64, z: f64, off: f64) -> Option<Built> {
        nearest(all, x, y, &|b| kind_of(b) == FLOOR && (b.top() - z).abs() < off && gap(b, x, y) < 2.0)
    }

    // Is this a panel of a roof with no floor of the house under it?
    pub(crate) fn stands_out(&self, b: &Built) -> bool {
        kind_of(b) == ROOF && self.blocks.frame_or_plan(b.x, b.y, b.z - HIGH - DECK, true, &[], &|o| kind_of(o) == FLOOR).is_none()
    }

    // The tile of a floor or a roof at the height z for the point q: the one it is over, or else the nearest beside it, one that can be there
    // before others, and of a roof one over the house before one that stands out from it: from below one cannot tell them apart well.
    fn lid(&self, kind: u8, g: &Grid, q: (f64, f64), z: f64) -> Built {
        let mut b = blank(kind);
        b.ux = g.way().0;
        b.uy = g.way().1;
        b.z = z;
        b.foot = z;
        b.over = true;
        let (u, v) = g.local(q.0, q.1);
        let (cu, cv) = ((u / SIDE).round() * SIDE, (v / SIDE).round() * SIDE);
        let mut best = 1.0e9;
        let mut out = b;
        // (for a roof two tiles each way: one that is planned already is no reason to go outside)
        let wide = if kind == ROOF { 2i32 } else { 1 };
        for n in 0..(2 * wide + 1) * (2 * wide + 1) {
            let (du, dv) = (n % (2 * wide + 1) - wide, n / (2 * wide + 1) - wide);
            if kind != ROOF && du != 0 && dv != 0 {
                continue;
            }
            let (tu, tv) = (cu + du as f64 * SIDE, cv + dv as f64 * SIDE);
            let p = g.world(tu, tv);
            b.x = p.0;
            b.y = p.1;
            let taken = self.blocks.frame_or_plan(b.x, b.y, z, true, &[], &|o| framing::covers(kind_of(o))).is_some();
            let can = !taken && self.storeys_against(&b).is_empty();
            let d = ((tu - u) * (tu - u) + (tv - v) * (tv - v)).sqrt() + if can { 0.0 } else { SIDE * 3.0 } + if self.stands_out(&b) { SIDE * 2.5 } else { 0.0 };
            if d < best {
                best = d;
                out = b;
            }
        }
        out
    }

    // Where the next piece of this kind goes, if that is over the first floor or on it as stairs are. `all`: the pieces near by, `from`,
    // `look`: the sight line, free as far as `stop`; `p`: what is looked at; `at`: whose hands it is; `gaze`: the way they face. None: it is a
    // piece for the ground, and survive_raise.rs finds its place.
    pub(crate) fn storey_spot(&self, all: &Vec<Built>, kind: u8, from: [f64; 3], look: [f64; 3], stop: f64, p: [f64; 3], at: [f64; 3], gaze: (f64, f64)) -> Option<Built> {
        let near = |q: (f64, f64)| (q.0 - at[0]) * (q.0 - at[0]) + (q.1 - at[1]) * (q.1 - at[1]) <= REACH * REACH;
        // where the sight line comes to the height z
        let crossing = |z: f64| -> Option<(f64, f64)> {
            let t = (z - from[2]) / look[2];
            let q = (from[0] + look[0] * t, from[1] + look[1] * t);
            if look[2].abs() > 0.02 && t > 0.0 && near(q) { Some(q) } else { None }
        };
        let ahead = |far: f64| (at[0] + gaze.0 * far, at[1] + gaze.1 * far);
        let on = self.floor_of(all, at[0], at[1], at[2], 3.0);
        if kind == FLIGHT {
            let floor = self.floor_of(all, p[0], p[1], p[2], 30.0).or(on);
            let mut b = blank(FLIGHT);
            match floor {
                Some(f) => {
                    b.x = f.x;
                    b.y = f.y;
                    b.ux = f.ux;
                    b.uy = f.uy;
                    b.z = f.top();
                }
                None => {
                    b.x = p[0];
                    b.y = p[1];
                    b.ux = gaze.0;
                    b.uy = gaze.1;
                    b.z = self.stand(p[0], p[1], at[2]);
                }
            }
            // up the way one looks
            let (a, c) = (gaze.0 * b.ux + gaze.1 * b.uy, -gaze.0 * b.uy + gaze.1 * b.ux);
            b.turn = if a.abs() >= c.abs() { if a >= 0.0 { EAST } else { WEST } } else if c >= 0.0 { NORTH } else { SOUTH };
            b.foot = b.z;
            return Some(b);
        }
        if framing::covers(kind) {
            // onto the walls that are looked up at, the lowest first
            let mut tops: Vec<(f64, Built)> = all.iter().filter(|b| framing::upright(kind_of(b)) && b.top() > from[2]).map(|b| (b.top(), *b)).collect();
            tops.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (z, w) in tops.iter() {
                if let Some(q) = crossing(*z).filter(|_q| look[2] > 0.0 && (*z - from[2]) / look[2] < stop + 6.0) {
                    return Some(self.lid(kind, &Grid::of(w), q, *z));
                }
            }
            if kind == ROOF || look[2] > UPWARD {
                // else on the walls that are nearest: one cannot look up far, so the higher one looks, the nearer it is, down to over one's head,
                // and never beyond the wall that is looked at
                let long = ((p[0] - at[0]) * (p[0] - at[0]) + (p[1] - at[1]) * (p[1] - at[1])).sqrt();
                let far = (REACH * (1.0 - (look[2] - UPWARD) / (HIGHEST - UPWARD))).max(0.0).min((long - 8.0).max(0.0));
                let p = if look[2] > UPWARD { let q = ahead(far); [q.0, q.1, p[2]] } else { p };
                let w = nearest(all, at[0], at[1], &|b| framing::upright(kind_of(b)) && b.top() > at[2] + 20.0 && b.z < at[2] + 30.0);
                match w {
                    Some(w) => return Some(self.lid(kind, &Grid::of(&w), (p[0], p[1]), w.top())),
                    None if kind == ROOF => {
                        let mut b = blank(ROOF);
                        b.x = p[0];
                        b.y = p[1];
                        b.ux = gaze.0;
                        b.uy = gaze.1;
                        b.z = at[2] + HIGH;
                        b.foot = b.z;
                        return Some(b);
                    }
                    None => {}
                }
            }
        }
        // on an upper floor the next goes there too
        let on = on.filter(|f| self.aloft(f))?;
        let q = crossing(on.top()).filter(|_q| look[2] < 0.0).unwrap_or(ahead(AHEAD));
        let g = Grid::of(&on);
        if kind == FLOOR {
            return Some(self.lid(FLOOR, &g, q, on.z));
        }
        let level: Vec<Built> = all.iter().filter(|b| (kind_of(b) == FLOOR && (b.z - on.z).abs() < 1.0) || (framing::upright(kind_of(b)) && (b.z - on.top()).abs() < 1.0)).copied().collect();
        let q = kept_in(&level, (at[0], at[1]), q);
        let mut b = edge(self, &level, &g, [q.0, q.1, on.top()], kind);
        b.z = on.top();
        b.foot = b.z;
        Some(b)
    }

    // Those of them that are for the ground: what survive_raise.rs lays its tiles and walls in line with.
    pub(crate) fn grounded(&self, all: &Vec<Built>) -> Vec<Built> {
        all.iter().filter(|b| !self.over_ground(b)).copied().collect()
    }
}

// The height of the four corners of a pitched panel over its foot, for frames.rs.
pub fn corners(b: &Built) -> [f64; 4] {
    [DECK + b.corner(0), DECK + b.corner(1), DECK + b.corner(2), DECK + b.corner(3)]
}
