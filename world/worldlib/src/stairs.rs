// stairs - the shapes a stair of an open house takes, and what walkers, zombies and the camera ask of them (docs/design/stairs.md). How they look is
// stairlooks.rs, drawn from the same numbers.
//
// A flight has a frame of its own: `u` from its foot edge the way it first climbs, `v` across, from 0 at the side its foot is on. In that frame there is
// one shape of each form, whichever way the plan turns it:
//   STRAIGHT  up along u. In a home its lowest steps may stand before the hole: on the floor in line (`toe`), or round a corner (`turn`)
//   HALF      up one lane along u, over a landing across the end, and back down u in the other lane: foot and head are at the same edge. Between the
//             lanes is a gap, or an open well as wide as the shaft leaves it
//   ROUND     round a post from the foot's side to the head's, three quarters of a circle
// The height walked on is a slope, not steps: a figure's hips follow it better.

use fang::math::{atan2, cos, sin};
use worldgen::houseplan::{FORM_HALF, FORM_HALF_FLIP, FORM_ROUND, FORM_ROUND_FLIP};

use crate::housewalk::{push_rect, Block, HEAD, HUNG_T, SLAB, STEP_UP};

pub const RISER: f64 = 7.2; // about how high a step is: 22 cm
pub const RAIL_UP: f64 = 32.0; // a handrail over the steps
pub const RAIL_T: f64 = 3.0;
const HEADROOM: f64 = 56.0; // what of a flight is lower than this over a walker's feet is in the way
pub const TURN_STEPS: usize = 3; // of a foot round a corner. Together they are lower than a walker steps: nobody has to go round them
pub const POST: f64 = 5.0; // the radius of a round stair's post
const FROM: f64 = 45.0; // a round stair's steps begin and end here, degrees from the line to its foot edge
const DEGREES: f64 = 57.29577951308232;

#[derive(Clone, Copy)]
pub struct Flight {
    pub floor: usize,
    pub b: Block, // the hole it comes up through; z0 the floor it leaves, z1 the floor it reaches
    pub up: u8, // the way it first climbs: 0 towards the back, 1 towards +a, 2 towards the front, 3 towards -a
    pub hung: bool, // it stands over the flight below, in the hole that one comes up through: open underneath
    pub open: bool, // and so is one of steel or planks on any floor
    pub walled: bool, // a HALF one that is open, but walled in below wherever nobody could stand upright
    pub form: u8, // the plan's (houseplan.rs)
    pub lane: f64, // how wide the lanes of a HALF are, and its landing deep
    pub toe: f64, // how far before the hole a straight one begins
    pub turn: u8, // it begins round a corner: 1 from the far side (its corner post stands at v = the width), 2 from the side v = 0
    pub rails: [bool; 3], // a banister along v = 0, along the other side and along the end: where no wall is
    pub skirt: [bool; 3], // and of those, which go down to the floor: beside a hung flight it keeps one out of the hole
}

// A piece of a flight that is a slope or level, in the flight's frame.
#[derive(Clone, Copy)]
pub struct Ramp {
    pub u0: f64,
    pub u1: f64,
    pub v0: f64,
    pub v1: f64,
    pub z0: f64, // its height at u0 and u1
    pub z1: f64,
}

impl Ramp {
    fn at(&self, u: f64) -> f64 {
        self.z0 + (self.z1 - self.z0) * ((u - self.u0) / (self.u1 - self.u0)).max(0.0).min(1.0)
    }
}

impl Flight {
    pub fn new(floor: usize, b: Block, up: u8, form: u8, hung: bool) -> Flight {
        let mut s = Flight { floor: floor, b: b, up: up, hung: hung, open: false, walled: false, form: form, lane: 0.0, toe: 0.0, turn: 0, rails: [false; 3], skirt: [false; 3] };
        s.lane = if s.wide() > 200.0 { 56.0 } else { ((s.wide() - 8.0) * 0.5).max(20.0) };
        s
    }

    // ---- its frame

    // How long the hole is the way the flight first climbs.
    pub fn run(&self) -> f64 {
        if self.up == 1 || self.up == 3 { self.b.a1 - self.b.a0 } else { self.b.f1 - self.b.f0 }
    }

    // And how wide.
    pub fn wide(&self) -> f64 {
        if self.up == 1 || self.up == 3 { self.b.f1 - self.b.f0 } else { self.b.a1 - self.b.a0 }
    }

    pub fn flipped(&self) -> bool {
        self.form == FORM_HALF_FLIP || self.form == FORM_ROUND_FLIP
    }

    pub fn half(&self) -> bool {
        self.form == FORM_HALF || self.form == FORM_HALF_FLIP
    }

    pub fn round(&self) -> bool {
        self.form == FORM_ROUND || self.form == FORM_ROUND_FLIP
    }

    pub fn local(&self, a: f64, f: f64) -> (f64, f64) {
        let b = &self.b;
        let (u, v) = match self.up {
            0 => (b.f1 - f, a - b.a0),
            1 => (a - b.a0, f - b.f0),
            2 => (f - b.f0, b.a1 - a),
            _ => (b.a1 - a, b.f1 - f),
        };
        if self.flipped() { (u, self.wide() - v) } else { (u, v) }
    }

    pub fn place(&self, u: f64, v: f64) -> (f64, f64) {
        let b = &self.b;
        let v = if self.flipped() { self.wide() - v } else { v };
        match self.up {
            0 => (b.a0 + v, b.f1 - u),
            1 => (b.a0 + u, b.f0 + v),
            2 => (b.a1 - v, b.f0 + u),
            _ => (b.a1 - u, b.f1 - v),
        }
    }

    // A box given in the flight's frame.
    pub fn block(&self, u0: f64, u1: f64, v0: f64, v1: f64, z0: f64, z1: f64) -> Block {
        let (p, q) = (self.place(u0, v0), self.place(u1, v1));
        Block::new(p.0.min(q.0), p.0.max(q.0), p.1.min(q.1), p.1.max(q.1), z0, z1)
    }

    // ---- its shape

    pub fn rise(&self) -> f64 {
        self.b.z1 - self.b.z0
    }

    // How many steps up it is. An even number with a landing in the middle.
    pub fn count(&self) -> usize {
        if self.half() {
            ((self.rise() / RISER * 0.5).round() as usize).max(2) * 2
        } else {
            ((self.rise() / RISER).round() as usize).max(3)
        }
    }

    // The middle of a round one, and how far its steps reach.
    pub fn hub(&self) -> (f64, f64, f64) {
        let r = self.run().min(self.wide()) * 0.5;
        (r, self.wide() * 0.5, r)
    }

    // How deep the square is in which the foot goes round a corner.
    pub fn turn_deep(&self) -> f64 {
        self.wide().min(46.0)
    }

    // How far its lowest steps stand out of the hole.
    pub fn fore(&self) -> f64 {
        if self.turn > 0 { self.turn_deep() } else { self.toe }
    }

    // Its slopes and its landing, in the order they are climbed.
    pub fn ramps(&self) -> Vec<Ramp> {
        let mut out = Vec::new();
        let (l, w, b) = (self.run(), self.wide(), self.b);
        let h = self.rise() / (self.count() as f64);
        if self.half() {
            let r = l - self.lane;
            let half = self.rise() * 0.5;
            out.push(Ramp { u0: 0.0, u1: r, v0: 0.0, v1: self.lane, z0: b.z0 + h * 0.5, z1: b.z0 + half });
            out.push(Ramp { u0: r, u1: l, v0: 0.0, v1: w, z0: b.z0 + half, z1: b.z0 + half });
            out.push(Ramp { u0: 0.0, u1: r, v0: w - self.lane, v1: w, z0: b.z1, z1: b.z0 + half + h * 0.4 });
        } else if !self.round() {
            let low = if self.turn > 0 { h * (TURN_STEPS as f64) } else { 0.0 };
            // (to the middle of the last step, which is level with the floor)
            let step = (l + self.toe) / (self.count() as f64 - if self.turn > 0 { TURN_STEPS as f64 } else { 0.0 });
            out.push(Ramp { u0: -self.toe, u1: l - step * 0.5, v0: 0.0, v1: w, z0: b.z0 + low + h * 0.5, z1: b.z1 });
        }
        out
    }

    // The angle round the post, from the line to the foot edge and on the way up; and the distance.
    fn around(&self, u: f64, v: f64) -> (f64, f64) {
        let (cu, cv, _) = self.hub();
        let (du, dv) = (u - cu, v - cv);
        let t = (atan2(-dv as f32, -du as f32) as f64) * DEGREES;
        (if t < 0.0 { t + 360.0 } else { t }, (du * du + dv * dv).sqrt())
    }

    // The height of a round one's steps at an angle.
    pub fn round_height(&self, t: f64) -> f64 {
        let h = self.rise() / (self.count() as f64);
        self.b.z0 + h * 0.5 + (self.rise() - h * 0.5) * ((t - FROM) / (360.0 - 2.0 * FROM)).max(0.0).min(1.0)
    }

    // Step k of a round one: from this angle to that.
    pub fn round_step(&self, k: usize) -> (f64, f64) {
        let d = (360.0 - 2.0 * FROM) / (self.count() as f64);
        (FROM + d * (k as f64), FROM + d * ((k + 1) as f64))
    }

    // Is there floor of the upper storey at (u, v), within the hole of a round one? Over its foot, where the next one begins, and at its head.
    pub fn round_floor(&self, u: f64, v: f64) -> bool {
        let (cu, cv, r) = self.hub();
        let (t, d) = self.around(u, v);
        u < cu && (v < cv || t > 360.0 - FROM || d > r)
    }

    // The highest of what it has to stand on at (a, f) that is not above `lim`.
    pub fn surface(&self, a: f64, f: f64, lim: f64) -> Option<f64> {
        let (u, v) = self.local(a, f);
        let (l, w) = (self.run(), self.wide());
        if u < -60.0 || u > l || v < 0.0 || v > w {
            return None;
        }
        let mut best: Option<f64> = None;
        let mut take = |z: f64| {
            if z <= lim && (best.is_none() || z > best.unwrap_or(0.0)) {
                best = Some(z);
            }
        };
        if self.round() {
            if u >= 0.0 {
                let (t, d) = self.around(u, v);
                if self.round_floor(u, v) {
                    take(self.b.z1);
                }
                if d <= self.hub().2 && t >= FROM && t <= 360.0 - FROM {
                    take(self.round_height(t));
                }
            }
            return best;
        }
        if self.turn > 0 && u < 0.0 && u >= -self.turn_deep() {
            let h = self.rise() / (self.count() as f64);
            let dv = if self.turn == 1 { w - v } else { v };
            let t = (atan2(dv as f32, -u as f32) as f64) * DEGREES / 90.0;
            take(self.b.z0 + h * (0.5 + t * (TURN_STEPS as f64)));
        }
        for q in self.ramps().iter() {
            if u >= q.u0 && u <= q.u1.max(if self.half() { 0.0 } else { l }) && v >= q.v0 && v <= q.v1 {
                take(q.at(u));
            }
        }
        best
    }

    // Is there a step of it at (a, f)?
    pub fn has(&self, a: f64, f: f64) -> bool {
        self.surface(a, f, 1.0e9).is_some()
    }

    // Is one with his feet at z on it, between the two floors?
    pub fn carries(&self, a: f64, f: f64, z: f64) -> bool {
        if !(z > self.b.z0 + 3.0 && z < self.b.z1 - 3.0) {
            return false;
        }
        match self.surface(a, f, z + STEP_UP) {
            // (not one who stands under it)
            Some(h) => (h - z).abs() < STEP_UP,
            None => false,
        }
    }

    // Does it stand on the floor, or can one see and go under it?
    pub fn closed(&self) -> bool {
        !self.hung && !self.open
    }

    // Where the way back up of a walled one is too low to stand under: the wall is there, across the lane.
    pub fn low(&self) -> f64 {
        let r = self.run() - self.lane;
        match self.ramps().last() {
            Some(q) => ((q.z0 - HUNG_T - HEADROOM - self.b.z0) / (q.z0 - q.z1) * r).max(0.0).min(r),
            None => 0.0,
        }
    }

    // Its banisters: the lines a rail follows, as thin ramps at the height of the steps. One ends where the rail round the hole above it takes over.
    pub fn banisters(&self) -> Vec<Ramp> {
        let mut out = Vec::new();
        let w = self.wide();
        if self.round() {
            return out;
        }
        let list = self.ramps();
        let top = self.b.z1 - SLAB - RAIL_UP - 2.0;
        let mut add = |q: &Ramp, v0: f64| {
            let mut r = Ramp { u0: q.u0.max(0.0), u1: q.u1, v0: v0, v1: v0 + RAIL_T, z0: q.at(q.u0.max(0.0)), z1: q.z1 };
            // (the outer ones only: the inner ones go on to the head)
            if v0 < 0.0 || v0 >= w {
                if r.z1 > top && r.z0 < top {
                    r.u1 = r.u0 + (r.u1 - r.u0) * (top - r.z0) / (r.z1 - r.z0);
                    r.z1 = top;
                } else if r.z0 > top && r.z1 < top {
                    r.u0 = r.u1 - (r.u1 - r.u0) * (top - r.z1) / (r.z0 - r.z1);
                    r.z0 = top;
                } else if r.z0 > top {
                    return;
                }
            }
            out.push(r);
        };
        if self.half() {
            add(&list[0], self.lane);
            add(&list[2], w - self.lane - RAIL_T);
            if self.rails[0] {
                add(&list[0], -RAIL_T);
                add(&list[1], -RAIL_T);
            }
            if self.rails[1] {
                add(&list[1], w);
                add(&list[2], w);
            }
        } else {
            if self.rails[0] {
                add(&list[0], -RAIL_T);
            }
            if self.rails[1] {
                add(&list[0], w);
            }
        }
        out
    }

    // And those across: at the end of a landing (its outside where no wall is, and its edge over an open well).
    pub fn crossbars(&self) -> Vec<Ramp> {
        let mut out = Vec::new();
        if self.half() {
            let (l, w, z) = (self.run(), self.wide(), (self.b.z0 + self.b.z1) * 0.5);
            let r = l - self.lane;
            if self.rails[2] {
                out.push(Ramp { u0: l, u1: l + RAIL_T, v0: 0.0, v1: w, z0: z, z1: z });
            }
            if w - 2.0 * self.lane > 20.0 {
                out.push(Ramp { u0: r - RAIL_T, u1: r, v0: self.lane, v1: w - self.lane, z0: z, z1: z });
            }
        }
        out
    }

    // Where banisters stand beside it on its own storey, from `from` behind its foot edge: who walks past keeps off them.
    pub fn sides(&self, from: f64) -> Vec<Block> {
        let (l, w, b) = (self.run(), self.wide(), self.b);
        let mut out = Vec::new();
        if self.round() {
            return out;
        }
        if self.rails[0] {
            out.push(self.block(from, l, -RAIL_T, 0.0, b.z0, b.z1));
        }
        if self.rails[1] {
            out.push(self.block(from, l, w, w + RAIL_T, b.z0, b.z1));
        }
        if self.rails[2] && self.half() {
            out.push(self.block(l, l + RAIL_T, 0.0, w, b.z0, b.z1));
        }
        out
    }

    // The sides that go down to the storey's floor, as thin ramps at the height of the steps.
    pub fn skirts(&self) -> Vec<Ramp> {
        let mut out = Vec::new();
        let w = self.wide();
        for q in self.ramps().iter() {
            for (e, v0) in [(0, -RAIL_T), (1, w)] {
                let near = if e == 0 { q.v0 < 1.0 } else { q.v1 > w - 1.0 };
                if self.skirt[e] && near {
                    let u0 = q.u0.max(0.0);
                    out.push(Ramp { u0: u0, u1: q.u1, v0: v0, v1: v0 + RAIL_T, z0: q.at(u0), z1: q.z1 });
                }
            }
        }
        out
    }

    // Pushes a walker (a disc of radius r at (a, f), feet at z) off what of it is too high to step onto, and holds him at its rails.
    pub fn push(&self, a: &mut f64, f: &mut f64, r: f64, z: f64) -> bool {
        if z > self.b.z1 + 1.0 || z + HEADROOM < self.b.z0 {
            return false;
        }
        if self.round() {
            return self.push_round(a, f, r, z);
        }
        let mut moved = false;
        for q in self.ramps().iter() {
            if self.walled && q.z1 < q.z0 && z < self.b.z0 + 12.0 {
                // (one on the floor below it comes up against its wall)
                moved = push_rect(a, f, r, &self.block(self.low(), q.u1, q.v0, q.v1, self.b.z0, q.z1)) || moved;
                continue;
            }
            let (u, _) = self.local(*a, *f);
            let u = u.max(q.u0).min(q.u1);
            let h = q.at(u);
            let end = if self.half() { q.u1 } else { self.run() };
            let under = if self.closed() { self.b.z0 } else { (h - HUNG_T).max(self.b.z0) };
            if z + HEADROOM > under && h > z + STEP_UP && push_rect(a, f, r, &self.block(q.u0, end, q.v0, q.v1, under, h)) {
                moved = true;
            }
        }
        for q in self.banisters().iter().chain(self.crossbars().iter()) {
            let (u, _) = self.local(*a, *f);
            let h = q.at(u.max(q.u0).min(q.u1));
            if z + HEAD > h && z + STEP_UP < h + RAIL_UP + 2.0 && push_rect(a, f, r, &self.block(q.u0, q.u1, q.v0, q.v1, h, h + RAIL_UP)) {
                moved = true;
            }
        }
        if self.skirt != [false; 3] && z + HEAD > self.b.z0 {
            let top = self.b.z1 - SLAB;
            for q in self.skirts().iter() {
                let (u, _) = self.local(*a, *f);
                if z + STEP_UP < (q.at(u.max(q.u0).min(q.u1)) + RAIL_UP).min(top) && push_rect(a, f, r, &self.block(q.u0, q.u1, q.v0, q.v1, self.b.z0, top)) {
                    moved = true;
                }
            }
            if self.skirt[2] && self.half() {
                let mid = (self.b.z0 + self.b.z1) * 0.5;
                if z + STEP_UP < mid + RAIL_UP && push_rect(a, f, r, &self.block(self.run(), self.run() + RAIL_T, 0.0, self.wide(), self.b.z0, mid)) {
                    moved = true;
                }
            }
        }
        moved
    }

    fn push_round(&self, a: &mut f64, f: &mut f64, r: f64, z: f64) -> bool {
        let (u, v) = self.local(*a, *f);
        let (cu, cv, big) = self.hub();
        let (t, d) = self.around(u, v);
        if d >= big + r || d < 1.0e-6 {
            return false;
        }
        let mut to = d;
        if t > FROM && t < 360.0 - FROM {
            let h = self.round_height(t);
            if (h - z).abs() < STEP_UP {
                // on its steps: between the post and the rail (one who comes to it from outside is kept there)
                to = if d < big { d.min(big - RAIL_T - r).max(POST + r) } else { big + r };
            } else if h > z && z + HEADROOM > h - HUNG_T {
                to = if d > big * 0.7 { big + r } else { d };
            }
        } else {
            to = d.max(POST + r);
        }
        if (to - d).abs() < 1.0e-9 {
            return false;
        }
        let p = self.place(cu + (u - cu) * to / d, cv + (v - cv) * to / d);
        *a = p.0;
        *f = p.1;
        true
    }

    // ---- the way over it

    // The points one goes through from `out` before its foot to `out` beyond its head.
    pub fn way(&self, out: f64) -> Vec<(f64, f64)> {
        let (l, w) = (self.run(), self.wide());
        let mut list: Vec<(f64, f64)> = Vec::new();
        if self.half() {
            let (m, half) = (l - self.lane * 0.5, self.lane * 0.5);
            list.extend([(-out, half), (m, half), (m, w - half), (-out, w - half)]);
        } else if self.round() {
            let (cu, cv, r) = self.hub();
            let mid = (r + POST) * 0.5;
            list.push((-out, cv - mid));
            for k in 0..8 {
                let t = ((FROM + 270.0 * (k as f64) / 7.0) / DEGREES) as f32;
                list.push((cu - mid * (cos(t) as f64), cv - mid * (sin(t) as f64)));
            }
            list.push((-out, cv + mid));
        } else {
            // (before the steps that stand out of the hole)
            list.extend([(-self.fore() - out, w * 0.5), (l + out, w * 0.5)]);
        }
        for p in list.iter_mut() {
            *p = self.place(p.0, p.1);
        }
        list
    }

    // The points `out` before the foot and beyond the head.
    pub fn ends(&self, out: f64) -> ((f64, f64), (f64, f64)) {
        let list = self.way(out);
        (list[0], list[list.len() - 1])
    }

    // Has one at (a, f), whose feet are on the storey it leads from (up: that of its foot), already taken it? Its first steps are hardly higher than
    // the floor, and a round one has floor in its hole before them.
    pub fn begun(&self, a: f64, f: f64, rising: bool) -> bool {
        if !self.b.has(a, f) {
            return false;
        }
        let (u, v) = self.local(a, f);
        let near = v < self.wide() * 0.5;
        if self.half() {
            // (upstairs the whole hole is steps; below one may stand under the other lane)
            !rising || near && u < 40.0
        } else if self.round() {
            u < self.hub().0 && near == rising
        } else {
            true
        }
    }

    // Where one at (a, f), on it or at one of its ends, goes next to get up, or down.
    pub fn next(&self, a: f64, f: f64, rising: bool) -> (f64, f64) {
        let (u, v) = self.local(a, f);
        let (l, w) = (self.run(), self.wide());
        let list = self.way(14.0);
        let last = list.len() - 1;
        if self.half() {
            let deep = l - self.lane * 0.5;
            // which of the lanes; on the landing the other's, once one is before it
            let first = v < w * 0.5;
            let near = |mid: f64| (v - mid).abs() < 6.0;
            return if rising {
                if u > l - self.lane && near(w - self.lane * 0.5) || u <= l - self.lane && u > 0.0 && !first {
                    list[3]
                } else if u > deep - 6.0 {
                    list[2]
                } else {
                    list[1]
                }
            } else if u > l - self.lane && near(self.lane * 0.5) || u <= l - self.lane && u > 0.0 && first {
                list[0]
            } else if u > deep - 6.0 {
                list[1]
            } else {
                list[2]
            };
        }
        if self.round() {
            let (t, _) = self.around(u, v);
            // (before its foot edge, and on the floor there, the way begins)
            if rising {
                if u < 0.0 || t < FROM - 4.0 {
                    return list[1];
                }
                for k in 0..8 {
                    if t < FROM + 270.0 * (k as f64) / 7.0 - 14.0 {
                        return list[k + 1];
                    }
                }
                return list[last];
            }
            if u < 0.0 || t > 360.0 - FROM + 4.0 {
                return list[last - 1];
            }
            for n in 0..8 {
                let k = 7 - n;
                if t > FROM + 270.0 * (k as f64) / 7.0 + 14.0 {
                    return list[k + 1];
                }
            }
            return list[0];
        }
        if rising { list[last] } else { list[0] }
    }

    // ---- what the camera minds, and what stands on the floor

    // The square of a foot round a corner, on the storey's floor.
    pub fn corner(&self) -> Option<Block> {
        if self.turn == 0 {
            return None;
        }
        Some(self.block(-self.turn_deep(), 0.0, 0.0, self.wide(), self.b.z0, self.b.z0 + self.rise() * (TURN_STEPS as f64) / (self.count() as f64)))
    }

    // Its steps as boxes: solid down to the floor where it is closed, else as thick as it is.
    pub fn boxes(&self) -> Vec<Block> {
        let mut out = Vec::new();
        if self.round() {
            let (cu, cv, r) = self.hub();
            for k in 0..self.count() {
                let (t0, t1) = self.round_step(k);
                let z = self.b.z0 + self.rise() * ((k + 1) as f64) / (self.count() as f64);
                let t = ((t0 + t1) * 0.5 / DEGREES) as f32;
                let (u, v) = (cu - r * 0.55 * (cos(t) as f64), cv - r * 0.55 * (sin(t) as f64));
                out.push(self.block(u - r * 0.25, u + r * 0.25, v - r * 0.25, v + r * 0.25, z - 5.0, z));
            }
            return out;
        }
        let n = self.count();
        let h = self.rise() / (n as f64);
        for q in self.ramps().iter() {
            let level = q.z0 == q.z1;
            let up = q.z1 > q.z0;
            let end = if self.half() { q.u1 } else { self.run() };
            let steps = if level {
                1
            } else if self.half() {
                n / 2 - 1
            } else {
                n - if self.turn > 0 { TURN_STEPS } else { 0 }
            };
            // (the floor or the landing it begins at)
            let foot = if level {
                q.z0 - h
            } else if self.half() {
                self.b.z0 + if up { 0.0 } else { self.rise() * 0.5 }
            } else {
                self.b.z1 - h * (steps as f64)
            };
            let g = (end - q.u0) / (steps as f64);
            for k in 0..steps {
                let top = foot + h * ((k + 1) as f64);
                let (u0, u1) = if up || level { (q.u0 + g * (k as f64), q.u0 + g * ((k + 1) as f64)) } else { (end - g * ((k + 1) as f64), end - g * (k as f64)) };
                let z0 = if self.closed() || self.walled && top - HUNG_T < self.b.z0 + HEADROOM { self.b.z0 } else { (top - HUNG_T).max(self.b.z0) };
                out.push(self.block(u0, u1, q.v0, q.v1, z0, top));
            }
        }
        out
    }
}
