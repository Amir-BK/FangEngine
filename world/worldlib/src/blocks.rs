// blocks - what the player has built: cubes of planks or metal and flights of steps (survival::building). Here is their geometry: walkers
// stand on them and are stopped by them, they stop sight, shots, cars and the camera, and they are drawn. Placing them is survive_build.rs.
// With none built every question is answered at once and nothing in the world is other than it was.
// The floors, walls, doorways and window walls of a house of one's own (survival::framing) stand among them: thin, with holes to see and go
// through. What they look like is frames.rs, how they are built survive_raise.rs. Their plans are kept here too.
//
// A block has its own frame: its middle (x, y) and the unit axis u = (ux, uy), v = (-uy, ux). Those that touch share one.

use fang::batch::Batch;
use crate::mats::{MAT_ENAMEL, MAT_WOOD};
use fang::color::Color;
use survival::building::{self, SIDE, STAIRS};
use survival::door;
use survival::framing::{self, Solids};
use survival::item::ItemId;
use survival::structure::{self, Stage, MAX_PARTS};

use crate::frames;
use crate::housewalk::{enter_box, push_rect, Block, STEP_UP};
use crate::obstacle::{Obstacle, KIND_BLOCK};
use crate::shapes::{pt, quad_pts};

const HALF: f64 = SIDE * 0.5;
const SPAN: f64 = 29.0; // the farthest a block reaches from its middle
const TALL: f64 = 58.0; // a walker's head: what starts lower than this above the feet is in its way
const DUCKS: f64 = 5.0; // what lies over one, a ceiling or a roof, only when it is this much lower: who jumps under one touches it, and it
                        // would push them out through the nearest wall
const BIN: f64 = 160.0; // blocks are found by the squares of this side they are in
const BINS: usize = 256;
const SEAM: f64 = 0.01; // so that no line slips through between two that touch
const STEPS: usize = 4; // of a flight
const NEAR: f64 = 900.0; // planks are drawn one by one within this
const FAR: f64 = 4500.0; // and nothing beyond this
const OVERHEAD: f64 = 50.0; // one that starts this high above the ground lets cars through

// The sides of a block, as bits of `hid` and as what a ray meets.
pub const EAST: u8 = 0; // +u
pub const NORTH: u8 = 1; // +v
pub const WEST: u8 = 2;
pub const SOUTH: u8 = 3;
pub const TOP: u8 = 4;
pub const UNDER: u8 = 5;

const CORNER: f64 = 3.0; // where two walls of a house meet they take up this much of each other

#[derive(Clone, Copy)]
pub struct Built {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub ux: f64,
    pub uy: f64,
    pub z: f64,    // its bottom; its top is SIDE above
    pub foot: f64, // how far down it is made: to the ground, where that falls away a little under it
    pub turn: u8,  // the side a flight goes up to: EAST ..= SOUTH; of a door, framing.rs; of a pitched roof, gables.rs
    pub over: bool, // well above the ground: a car goes under it
    pub left: f64, // of its strength, 1 to 0
    pub hid: u8,   // the sides that another block covers; of a pitched roof how high its corners are, two bits each (storeys.rs)
}

impl Built {
    pub fn local(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (x - self.x, y - self.y);
        (dx * self.ux + dy * self.uy, -dx * self.uy + dy * self.ux)
    }

    pub fn world(&self, u: f64, v: f64) -> (f64, f64) {
        (self.x + self.ux * u - self.uy * v, self.y + self.uy * u + self.ux * v)
    }

    pub fn top(&self) -> f64 {
        self.z + if self.framed() { framing::tall(framing::kind_of(self.kind)) } else { SIDE }
    }

    // Is it a piece of a house (survival::framing)?
    pub fn framed(&self) -> bool {
        framing::is(self.kind)
    }

    // Half of what it takes up across its axis.
    pub fn half(&self) -> f64 {
        if self.framed() { framing::half_across(framing::kind_of(self.kind)) } else { HALF }
    }

    // Does it lie over something: a pitched roof, or a floor that is up on walls?
    pub fn roofs(&self) -> bool {
        self.framed() && (framing::kind_of(self.kind) == framing::ROOF || (framing::kind_of(self.kind) == framing::FLOOR && self.over && self.foot > self.z - 0.5))
    }

    // An open door?
    pub fn open(&self) -> bool {
        self.framed() && framing::kind_of(self.kind) == framing::DOORWAY && self.turn & framing::OPEN != 0
    }

    // Half the stairs of a storey?
    pub fn flight(&self) -> bool {
        self.framed() && framing::kind_of(self.kind) == framing::FLIGHT
    }

    // Is it walked up as a slope?
    fn slopes(&self) -> bool {
        self.kind == STAIRS || self.flight()
    }

    // Is it a pitched roof?
    pub(crate) fn pitched(&self) -> bool {
        self.framed() && framing::kind_of(self.kind) == framing::ROOF
    }

    // How high a corner of a pitched roof is over the top of its panel; they go round: (-, -), (+, -), (+, +), (-, +).
    pub fn corner(&self, k: usize) -> f64 {
        ((self.hid >> (2 * (k & 3))) & 3) as f64 * framing::PITCH
    }

    // Does the fold of a pitched panel go from its first corner to its third? (Else from the second to the fourth: by the one that differs.)
    pub fn folds(&self) -> bool {
        let c = [self.corner(0), self.corner(1), self.corner(2), self.corner(3)];
        (c[0] - c[2]).abs() >= (c[1] - c[3]).abs()
    }

    // The height of the roof over the top of its panel at (u, v).
    fn pitch(&self, u: f64, v: f64) -> f64 {
        if let Some(g) = self.gable() {
            return g.height(if g.along_v { u } else { v });
        }
        let (s, t) = (((u + HALF) / SIDE).max(0.0).min(1.0), ((v + HALF) / SIDE).max(0.0).min(1.0));
        let c = [self.corner(0), self.corner(1), self.corner(2), self.corner(3)];
        if self.folds() {
            if s >= t { c[0] + (c[1] - c[0]) * s + (c[2] - c[1]) * t } else { c[0] + (c[3] - c[0]) * t + (c[2] - c[3]) * s }
        } else if s + t <= 1.0 {
            c[0] + (c[1] - c[0]) * s + (c[3] - c[0]) * t
        } else {
            c[2] + (c[3] - c[2]) * (1.0 - s) + (c[1] - c[2]) * (1.0 - t)
        }
    }

    // What of a piece of a house stops bodies, or sight.
    fn solids(&self, bodies: bool) -> Solids {
        if bodies { framing::bodies(self.kind, self.open()) } else { framing::blinds(self.kind, self.open()) }
    }

    fn solid(&self, s: &framing::Solid) -> Block {
        let (u, v) = (s.u, s.v);
        if self.flight() {
            // (turned to where it goes up, and closed down to the floor)
            let top = self.z + s.z.1;
            return match self.turn {
                EAST => Block::new(u.0, u.1, v.0, v.1, self.foot, top),
                NORTH => Block::new(v.0, v.1, u.0, u.1, self.foot, top),
                WEST => Block::new(-u.1, -u.0, v.0, v.1, self.foot, top),
                _ => Block::new(v.0, v.1, -u.1, -u.0, self.foot, top),
            };
        }
        Block::new(u.0, u.1, v.0, v.1, self.z + s.z.0, self.z + s.z.1)
    }

    // All of it as one box in its own frame, from its underside; stairs are closed down to the floor.
    pub fn box_of(&self) -> Block {
        Block::new(-HALF, HALF, -self.half(), self.half(), if self.flight() { self.foot } else { self.z }, self.top())
    }

    // Is it under a trunk at (x, y), which is asked after only every `apart` along that? A wall is thinner than this.
    pub fn bears_at(&self, x: f64, y: f64, apart: f64) -> bool {
        let (u, v) = self.local(x, y);
        u.abs() <= HALF && v.abs() <= self.half().max(apart * 0.5)
    }

    // How far up the flight (u, v) is: -HALF at its foot.
    fn along(&self, u: f64, v: f64) -> f64 {
        match self.turn {
            EAST => u,
            NORTH => v,
            WEST => -u,
            _ => -v,
        }
    }

    // The height one stands at on it at (u, v): a flight is walked as a slope.
    pub fn height(&self, u: f64, v: f64) -> f64 {
        if !self.slopes() {
            return self.top() + if self.pitched() { self.pitch(u, v) } else { 0.0 };
        }
        self.z + (self.along(u, v) + HALF).max(0.0).min(SIDE) * if self.kind == STAIRS { 1.0 } else { framing::RISE / SIDE }
    }

    // Its solid parts, (u, v) as (a, f): one, or one for each step.
    pub fn parts(&self) -> usize {
        if self.kind == STAIRS { STEPS } else { 1 }
    }

    pub fn part(&self, k: usize) -> Block {
        if self.kind != STAIRS {
            return Block::new(-HALF, HALF, -HALF, HALF, self.foot, self.top());
        }
        let from = -HALF + SIDE * (k as f64) / (STEPS as f64);
        let top = self.z + SIDE * ((k + 1) as f64) / (STEPS as f64);
        match self.turn {
            EAST => Block::new(from, HALF, -HALF, HALF, self.foot, top),
            NORTH => Block::new(-HALF, HALF, from, HALF, self.foot, top),
            WEST => Block::new(-HALF, -from, -HALF, HALF, self.foot, top),
            _ => Block::new(-HALF, HALF, -HALF, -from, self.foot, top),
        }
    }

    pub fn has(&self, x: f64, y: f64) -> bool {
        let (u, v) = self.local(x, y);
        u.abs() <= HALF && v.abs() <= self.half()
    }

    // The place next to it on that side, for a block of the same frame.
    pub fn beside(&self, side: u8) -> (f64, f64, f64) {
        let (x, y) = match side {
            EAST => self.world(SIDE, 0.0),
            NORTH => self.world(0.0, SIDE),
            WEST => self.world(-SIDE, 0.0),
            SOUTH => self.world(0.0, -SIDE),
            _ => (self.x, self.y),
        };
        let z = if side == TOP { self.z + SIDE } else if side == UNDER { self.z - SIDE } else { self.z };
        (x, y, z)
    }

    // Do two of them take up the same space? (Touching is not that.)
    pub fn meets(&self, o: &Built) -> bool {
        if self.z + 1.0 > o.top() || o.z + 1.0 > self.top() {
            return false;
        }
        let (dx, dy) = (o.x - self.x, o.y - self.y);
        let (one_v, two_v) = (self.half(), o.half());
        let touch = if self.framed() || o.framed() { CORNER } else { 1.0 };
        // two boxes: apart if they are along one of the four axes
        for a in [(self.ux, self.uy), (-self.uy, self.ux), (o.ux, o.uy), (-o.uy, o.ux)] {
            let one = HALF * (self.ux * a.0 + self.uy * a.1).abs() + one_v * (-self.uy * a.0 + self.ux * a.1).abs();
            let two = HALF * (o.ux * a.0 + o.uy * a.1).abs() + two_v * (-o.uy * a.0 + o.ux * a.1).abs();
            if (dx * a.0 + dy * a.1).abs() > one + two - touch {
                return false;
            }
        }
        true
    }

    fn obstacle(&self) -> Obstacle {
        let mut o = Obstacle::new(KIND_BLOCK);
        o.x = self.x;
        o.y = self.y;
        o.ux = self.ux;
        o.uy = self.uy;
        o.hu = HALF;
        o.hv = HALF;
        o.z0 = self.foot;
        o.top = self.top();
        o.rooftop = self.over;
        o
    }

    // Is a body of radius r with its feet at z in what of a piece of a house stops bodies?
    pub fn catches(&self, x: f64, y: f64, r: f64, z: f64) -> bool {
        let (u, v) = self.local(x, y);
        let s = self.solids(true);
        (0..s.count).any(|k| {
            let c = self.solid(&s.list[k]);
            let (gu, gv) = (u - u.max(c.a0).min(c.a1), v - v.max(c.f0).min(c.f1));
            Blocks::bars(self, &c, z) && gu * gu + gv * gv < r * r
        })
    }

    // What a piece of a house still bears before there is a way through it.
    pub fn holds(&self) -> f64 {
        let (kind, count) = (framing::kind_of(self.kind), framing::stage_of(self.kind));
        let mut hp = self.left * framing::strength(kind, count);
        if kind == framing::DOORWAY && count == framing::BARRED {
            hp -= framing::worn_by(self.turn);
        }
        if kind == framing::DOORWAY { (hp - framing::strength(kind, 1)).max(1.0) } else { hp }
    }

    // The same of a piece of a house, for each thing in it that stops bodies.
    fn obstacles(&self, out: &mut Vec<Obstacle>) {
        let s = self.solids(true);
        for k in 0..s.count {
            let c = self.solid(&s.list[k]);
            let mut o = self.obstacle();
            let (x, y) = self.world((c.a0 + c.a1) * 0.5, (c.f0 + c.f1) * 0.5);
            o.x = x;
            o.y = y;
            o.hu = (c.a1 - c.a0) * 0.5;
            o.hv = (c.f1 - c.f0) * 0.5;
            o.z0 = c.z0;
            o.top = c.z1;
            out.push(o);
        }
    }
}

// The next stage of a piece of a house that is planned, and what was brought for it. `b.kind` is what it will be then.
#[derive(Clone, Copy)]
pub struct Plan {
    pub b: Built,
    pub filled: [u16; MAX_PARTS],
    pub progress: f64, // seconds worked on it
}

impl Plan {
    pub fn stage(&self) -> Stage {
        framing::stage(framing::kind_of(self.b.kind), framing::stage_of(self.b.kind) - 1)
    }

    pub fn fed(&self) -> bool {
        self.filled.iter().any(|n| *n > 0)
    }

    pub fn ready(&self) -> bool {
        structure::all_fed(&self.stage(), &self.filled)
    }

    // What was brought, to be given back.
    pub fn brought(&self) -> Vec<(ItemId, u16)> {
        let s = self.stage();
        (0..MAX_PARTS).map(|k| (s.parts[k].item, self.filled[k])).filter(|m| m.1 > 0).collect()
    }
}

// A door on its way.
#[derive(Clone, Copy)]
pub struct Swing {
    pub at: [f64; 3],
    pub far: bool,  // the side it opens to
    pub open: bool, // where it goes
    pub done: f64,  // 0 to 1
}

pub struct Blocks {
    pub list: Vec<Built>,
    pub stamp: u64,
    pub camp: Vec<(u32, Obstacle)>, // the solid ones of what was crafted to stand somewhere, by number (survive_camp.rs sets it each step)
    pub plans: Vec<Plan>,
    pub swings: Vec<Swing>,
    pub framed: bool, // is there a piece of a house among them?
    pub roofed: bool, // and one that lies over something?
    pub(crate) stale: bool, // they are others than when storeys.rs last looked at them
    pub(crate) inner: Vec<bool>, // which of them lie over a room (storeys.rs)
    bins: Vec<Vec<u16>>, // which are in the squares that share a number
}

fn square(x: f64) -> i32 {
    (x / BIN).floor() as i32
}

fn bin_of(cx: i32, cy: i32) -> usize {
    ((cx.wrapping_mul(73856093) ^ cy.wrapping_mul(19349663)) as u32 as usize) % BINS
}

impl Blocks {
    pub fn none() -> Blocks {
        Blocks { list: Vec::new(), stamp: 0, camp: Vec::new(), plans: Vec::new(), swings: Vec::new(), framed: false, roofed: false, stale: false, inner: Vec::new(), bins: Vec::new() }
    }

    pub fn any(&self) -> bool {
        self.list.len() > 0
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.camp.clear();
        self.plans.clear();
        self.swings.clear();
        self.framed = false;
        self.roofed = false;
        self.stale = false;
        self.inner.clear();
        self.bins.clear();
        self.stamp = self.stamp.wrapping_add(1);
    }

    // Puts one there: is there room for it?
    pub fn add(&mut self, b: Built) -> bool {
        if self.list.len() >= building::MOST || self.taken(&b) {
            return false;
        }
        self.list.push(b);
        self.sort(b.x, b.y);
        self.stamp = self.stamp.wrapping_add(1);
        true
    }

    pub fn remove(&mut self, i: usize) -> Built {
        let b = self.list.remove(i);
        self.sort(b.x, b.y);
        self.stamp = self.stamp.wrapping_add(1);
        b
    }

    // Piece `i` of a house is another now: a stage more or less, its door open or shut.
    pub fn become_kind(&mut self, i: usize, kind: u8, turn: u8, left: f64) {
        self.stale = self.stale || framing::closes(self.list[i].kind) != framing::closes(kind);
        self.list[i].kind = kind;
        self.list[i].turn = turn;
        self.list[i].left = left;
        self.stamp = self.stamp.wrapping_add(1);
    }

    // The plan that is for the place of this one.
    pub fn plan_at(&self, b: &Built) -> Option<usize> {
        self.plans.iter().position(|p| (p.b.x - b.x).abs() < 1.0 && (p.b.y - b.y).abs() < 1.0 && (p.b.z - b.z).abs() < 1.0)
    }

    // After a change at (x, y): the squares, and which sides are covered there.
    fn sort(&mut self, x: f64, y: f64) {
        self.bins.clear();
        for _n in 0..BINS {
            self.bins.push(Vec::new());
        }
        for i in 0..self.list.len() {
            let b = bin_of(square(self.list[i].x), square(self.list[i].y));
            self.bins[b].push(i as u16);
        }
        self.framed = self.list.iter().any(|b| b.framed());
        self.roofed = self.list.iter().any(|b| b.roofs());
        self.stale = true;
        for i in self.pick(x - SIDE, x + SIDE, y - SIDE, y + SIDE) {
            let b = self.list[i];
            if b.framed() {
                continue;
            }
            let mut hid = 0;
            for side in 0..6u8 {
                let (x, y, z) = b.beside(side);
                if let Some(k) = self.at(x, y, z) {
                    // (one that is turned, or a flight, leaves something to see)
                    if self.list[k].kind != STAIRS && !self.list[k].framed() && (self.list[k].ux - b.ux).abs() + (self.list[k].uy - b.uy).abs() < 0.01 {
                        hid |= 1 << side;
                    }
                }
            }
            self.list[i].hid = hid;
        }
    }

    // Those that may reach into the rectangle.
    pub(crate) fn pick(&self, x0: f64, x1: f64, y0: f64, y1: f64) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        if self.list.len() == 0 {
            return out;
        }
        let (x0, x1, y0, y1) = (x0 - SPAN, x1 + SPAN, y0 - SPAN, y1 + SPAN);
        let (cx0, cx1, cy0, cy1) = (square(x0), square(x1), square(y0), square(y1));
        let squares = ((cx1 - cx0 + 1) as i64) * ((cy1 - cy0 + 1) as i64);
        if squares > 40 || squares > self.list.len() as i64 {
            for i in 0..self.list.len() {
                let b = &self.list[i];
                if b.x >= x0 && b.x <= x1 && b.y >= y0 && b.y <= y1 {
                    out.push(i);
                }
            }
            return out;
        }
        for cy in cy0..(cy1 + 1) {
            for cx in cx0..(cx1 + 1) {
                let bin = &self.bins[bin_of(cx, cy)];
                for k in 0..bin.len() {
                    let b = &self.list[bin[k] as usize];
                    // (other squares share the number)
                    if square(b.x) == cx && square(b.y) == cy && b.x >= x0 && b.x <= x1 && b.y >= y0 && b.y <= y1 {
                        out.push(bin[k] as usize);
                    }
                }
            }
        }
        out
    }

    fn along(&self, a: [f64; 3], b: [f64; 3]) -> Vec<usize> {
        self.pick(a[0].min(b[0]), a[0].max(b[0]), a[1].min(b[1]), a[1].max(b[1]))
    }

    // The one whose middle is at (x, y) and whose bottom is at z.
    pub fn at(&self, x: f64, y: f64, z: f64) -> Option<usize> {
        for i in self.pick(x, x, y, y) {
            let b = &self.list[i];
            if (b.x - x).abs() < 1.0 && (b.y - y).abs() < 1.0 && (b.z - z).abs() < 1.0 {
                return Some(i);
            }
        }
        None
    }

    // Is there one where this would be?
    pub fn taken(&self, b: &Built) -> bool {
        for i in self.pick(b.x - SPAN, b.x + SPAN, b.y - SPAN, b.y + SPAN) {
            if self.list[i].meets(b) {
                return true;
            }
        }
        false
    }

    // The nearest cube to (x, y) within `far` in plan that is about at the height z.
    pub fn nearest(&self, x: f64, y: f64, z: f64, far: f64) -> Option<usize> {
        let mut best = far * far;
        let mut found = None;
        for i in self.pick(x - far, x + far, y - far, y + far) {
            let b = &self.list[i];
            let d = (b.x - x) * (b.x - x) + (b.y - y) * (b.y - y);
            if d < best && (b.z - z).abs() < far && !b.framed() {
                best = d;
                found = Some(i);
            }
        }
        found
    }

    // ---- walkers --------------------------------------------------------------------------------------------------------

    // The highest top at (x, y) not more than a step above z.
    pub fn surface(&self, x: f64, y: f64, z: f64) -> Option<f64> {
        let mut best: Option<f64> = None;
        for i in self.pick(x, x, y, y) {
            let b = &self.list[i];
            let (u, v) = b.local(x, y);
            if u.abs() > HALF || v.abs() > b.half() {
                continue;
            }
            let h = b.height(u, v);
            if h <= z + STEP_UP && (best.is_none() || h > best.unwrap_or(0.0)) {
                best = Some(h);
            }
        }
        best
    }

    // The piece of a house somebody at (x, y, z) stands on.
    pub fn under_foot(&self, x: f64, y: f64, z: f64) -> Option<Built> {
        const OFF: f64 = 3.0;
        for i in self.pick(x, x, y, y) {
            let b = &self.list[i];
            let (u, v) = b.local(x, y);
            if b.framed() && u.abs() <= HALF && v.abs() <= b.half() && (b.height(u, v) - z).abs() < OFF {
                return Some(*b);
            }
        }
        None
    }

    // The same if it is stairs.
    pub fn flight_at(&self, x: f64, y: f64, z: f64) -> Option<Built> {
        self.under_foot(x, y, z).filter(|b| b.flight())
    }

    // How high the pieces of houses are that hold up a trunk at (x, y) (Built::bears_at), none higher than about z. Stairs and roofs slope.
    pub fn ledge(&self, x: f64, y: f64, z: f64, apart: f64) -> Option<f64> {
        if !self.framed {
            return None;
        }
        let mut best: Option<f64> = None;
        for i in self.pick(x - apart, x + apart, y - apart, y + apart) {
            let b = &self.list[i];
            if !b.framed() || !b.bears_at(x, y, apart) {
                continue;
            }
            let (u, v) = b.local(x, y);
            let top = b.height(u, v);
            if top <= z + STEP_UP && best.map_or(true, |h| top > h) {
                best = Some(top);
            }
        }
        best
    }

    // Is a walker with its feet at z stopped by the block, whose nearest point to it is (u, v)?
    fn stops(b: &Built, u: f64, v: f64, z: f64) -> bool {
        b.foot < z + TALL && b.height(u, v) > z + STEP_UP
    }

    // The same of a part of a piece of a house.
    fn bars(b: &Built, c: &Block, z: f64) -> bool {
        let head = if framing::covers(framing::kind_of(b.kind)) { TALL - DUCKS } else { TALL };
        c.z0 < z + head && c.z1 > z + STEP_UP
    }

    // Where a walker of radius r with its feet at z that goes straight from p to q first comes against a piece of a house, as a fraction of
    // the way, and against which.
    pub fn barrier(&self, p: (f64, f64), q: (f64, f64), z: f64, r: f64) -> Option<(f64, usize)> {
        if !self.framed {
            return None;
        }
        let mut best = 1.0;
        let mut which = None;
        for i in self.pick(p.0.min(q.0) - r, p.0.max(q.0) + r, p.1.min(q.1) - r, p.1.max(q.1) + r) {
            let b = &self.list[i];
            if !b.framed() {
                continue;
            }
            let (pu, pv) = b.local(p.0, p.1);
            let (qu, qv) = b.local(q.0, q.1);
            let s = b.solids(true);
            for k in 0..s.count {
                let mut c = b.solid(&s.list[k]);
                if !Blocks::bars(b, &c, z) {
                    continue;
                }
                c.z0 = -1.0;
                c.z1 = 1.0;
                let t = enter_box([pu, pv, 0.0], [qu, qv, 0.0], &c, r);
                if t < best || (t <= best && which.is_none()) {
                    best = t;
                    which = Some(i);
                }
            }
        }
        which.map(|i| (best, i))
    }

    // Is there still a piece at that place?
    pub fn stands_at(&self, at: [f64; 3]) -> bool {
        self.pick(at[0] - 1.0, at[0] + 1.0, at[1] - 1.0, at[1] + 1.0).into_iter().any(|i| self.list[i].x == at[0] && self.list[i].y == at[1] && self.list[i].z == at[2])
    }

    // Nobody gets through a wall in one step, however fast: where one who would go from p to q is held up, if a wall is between.
    pub fn hold(&self, p: (f64, f64), q: (f64, f64), z: f64) -> Option<(f64, f64)> {
        let (t, _i) = self.barrier(p, q, z, 0.0)?;
        if t <= 0.0 {
            return None; // (in it already: it is pushed out)
        }
        let long = ((q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1)).sqrt().max(1.0e-6);
        let t = (t - 0.5 / long).max(0.0);
        Some((p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t))
    }

    // Pushes a disc of radius r out of them. True if it moved.
    pub fn push(&self, x: &mut f64, y: &mut f64, r: f64, z: f64) -> bool {
        let mut moved = false;
        for i in self.pick(*x - r, *x + r, *y - r, *y + r) {
            let b = &self.list[i];
            let (mut u, mut v) = b.local(*x, *y);
            if b.framed() && !b.flight() {
                let s = b.solids(true);
                for k in 0..s.count {
                    let c = b.solid(&s.list[k]);
                    if Blocks::bars(b, &c, z) && push_rect(&mut u, &mut v, r, &c) {
                        let p = b.world(u, v);
                        *x = p.0;
                        *y = p.1;
                        moved = true;
                    }
                }
                continue;
            }
            if !Blocks::stops(b, u.max(-HALF).min(HALF), v.max(-HALF).min(HALF), z) {
                continue;
            }
            if push_rect(&mut u, &mut v, r, &Block::new(-HALF, HALF, -HALF, HALF, b.foot, b.top())) {
                let p = b.world(u, v);
                *x = p.0;
                *y = p.1;
                moved = true;
            }
        }
        moved
    }

    // The one that a walker of radius r at (x, y), feet at z, which wants to go along the unit vector (dx, dy), is up against
    // (World::door_ahead's question).
    pub fn ahead(&self, x: f64, y: f64, z: f64, r: f64, dx: f64, dy: f64) -> Option<usize> {
        let mut best = 1.0e12;
        let mut found = None;
        let far = r + door::BASH_TOUCH;
        for i in self.pick(x - far, x + far, y - far, y + far) {
            let b = &self.list[i];
            let (u, v) = b.local(x, y);
            if b.framed() && !b.flight() {
                let s = b.solids(true);
                for k in 0..s.count {
                    let c = b.solid(&s.list[k]);
                    if !Blocks::bars(b, &c, z) {
                        continue;
                    }
                    let q = b.world(u.max(c.a0).min(c.a1), v.max(c.f0).min(c.f1));
                    let (gx, gy) = (q.0 - x, q.1 - y);
                    let gap = (gx * gx + gy * gy).sqrt();
                    if gap > far || (gap > 1.0e-6 && (gx * dx + gy * dy) / gap < door::BASH_AHEAD) {
                        continue;
                    }
                    // (on the scale of the cubes', which goes by their middles)
                    let d = (gap + HALF) * (gap + HALF);
                    if d < best {
                        best = d;
                        found = Some(i);
                    }
                }
                continue;
            }
            let (nu, nv) = (u.max(-HALF).min(HALF), v.max(-HALF).min(HALF));
            if !Blocks::stops(b, nu, nv, z) {
                continue;
            }
            let q = b.world(nu, nv);
            let (gx, gy) = (q.0 - x, q.1 - y);
            let gap = (gx * gx + gy * gy).sqrt();
            if gap > far || (gap > 1.0e-6 && (gx * dx + gy * dy) / gap < door::BASH_AHEAD) {
                continue;
            }
            // (of two over each other the lower one)
            let d = (b.x - x) * (b.x - x) + (b.y - y) * (b.y - y) + (b.z - z).abs();
            if d < best {
                best = d;
                found = Some(i);
            }
        }
        found
    }

    // ---- sight, shots and the camera ------------------------------------------------------------------------------------

    // Where the line from p to q first is in one of them grown by `grow`, as a fraction of it, and in which; 2 if in none.
    // (One sees and shoots between the studs of a wall.)
    pub fn enter(&self, p: [f64; 3], q: [f64; 3], grow: f64) -> (f64, usize) {
        self.first(p, q, grow, false)
    }

    // The same for the camera, which does not go through a window either: how far it may go.
    pub fn view(&self, p: [f64; 3], q: [f64; 3], grow: f64) -> f64 {
        let mut best = self.enter(p, q, grow).0;
        if !self.framed {
            return best;
        }
        for i in self.along(p, q) {
            let b = &self.list[i];
            if let Some(hole) = if b.framed() { framing::hole(b.kind) } else { None } {
                let (pu, pv) = b.local(p[0], p[1]);
                let (qu, qv) = b.local(q[0], q[1]);
                best = best.min(enter_box([pu, pv, p[2]], [qu, qv, q[2]], &b.solid(&hole), grow));
            }
        }
        best
    }

    // As enter, for a blow or a car, which the studs stop too.
    pub fn struck(&self, p: [f64; 3], q: [f64; 3]) -> (f64, usize) {
        self.first(p, q, 0.0, true)
    }

    // Is a piece of a house between a gun at `a`, fired towards `b`, and the middle of who stands at (x, y)? Whoever presses against a thin
    // wall reaches through it a little, and is behind it all the same.
    pub fn shields(&self, a: [f64; 3], b: [f64; 3], x: f64, y: f64) -> bool {
        if !self.framed {
            return false;
        }
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let flat = d[0] * d[0] + d[1] * d[1];
        if flat < 1.0e-9 {
            return false;
        }
        let t = ((x - a[0]) * d[0] + (y - a[1]) * d[1]) / flat;
        if t <= 0.0 {
            return false;
        }
        let (far, i) = self.enter(a, [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t], 0.0);
        far <= 1.0 && self.list[i].framed()
    }

    // Is somebody at (x, y, z) close to a wall of a house of one's own?
    pub fn hems(&self, x: f64, y: f64, z: f64) -> bool {
        const CLOSE: f64 = 60.0;
        self.framed && self.pick(x - CLOSE, x + CLOSE, y - CLOSE, y + CLOSE).into_iter().any(|i| {
            let b = &self.list[i];
            b.framed() && b.half() < HALF && b.z < z + TALL && b.top() > z && (b.x - x).abs() < CLOSE && (b.y - y).abs() < CLOSE
        })
    }

    fn first(&self, p: [f64; 3], q: [f64; 3], grow: f64, bodies: bool) -> (f64, usize) {
        let grow = grow.max(SEAM);
        let mut best = 2.0;
        let mut which = 0;
        for i in self.along(p, q) {
            let b = &self.list[i];
            let (pu, pv) = b.local(p[0], p[1]);
            let (qu, qv) = b.local(q[0], q[1]);
            if b.framed() {
                if b.pitched() {
                    // (what one sees of it, not the flat of it that holds a body)
                    let t = b.enter_roof([pu, pv, p[2]], [qu, qv, q[2]], grow);
                    if t < best {
                        best = t;
                        which = i;
                    }
                    continue;
                }
                let s = b.solids(bodies);
                for k in 0..s.count {
                    let t = enter_box([pu, pv, p[2]], [qu, qv, q[2]], &b.solid(&s.list[k]), grow);
                    if t < best {
                        best = t;
                        which = i;
                    }
                }
                continue;
            }
            for k in 0..b.parts() {
                let t = enter_box([pu, pv, p[2]], [qu, qv, q[2]], &b.part(k), grow);
                if t < best {
                    best = t;
                    which = i;
                }
            }
        }
        (best, which)
    }

    // The cube a ray from p to q meets first, how far along, and through which side; a flight counts as the whole cube. One that p is
    // in is not met.
    pub fn met(&self, p: [f64; 3], q: [f64; 3]) -> Option<(usize, f64, u8)> {
        let mut best = 1.0;
        let mut found = None;
        for i in self.along(p, q) {
            let b = &self.list[i];
            if b.framed() {
                continue;
            }
            let (pu, pv) = b.local(p[0], p[1]);
            let (qu, qv) = b.local(q[0], q[1]);
            let t = enter_box([pu, pv, p[2]], [qu, qv, q[2]], &Block::new(-HALF, HALF, -HALF, HALF, b.foot, b.top()), SEAM);
            if t <= 0.0 || t > best {
                continue;
            }
            // the side whose plane the point is on
            let at = [pu + (qu - pu) * t, pv + (qv - pv) * t, p[2] + (q[2] - p[2]) * t];
            let gaps = [HALF - at[0], HALF - at[1], at[0] + HALF, at[1] + HALF, b.top() - at[2], at[2] - b.foot];
            let mut side = 0;
            for k in 1..6 {
                if gaps[k] < gaps[side] {
                    side = k;
                }
            }
            best = t;
            found = Some((i, t, side as u8));
        }
        found
    }

    // HouseWalk::stand_off: moves the point the camera looks from sideways until none of them is within `room` of it.
    pub fn stand_off(&self, p: &mut [f64; 3], room: f64) {
        for _turn in 0..3 {
            for i in self.pick(p[0] - room, p[0] + room, p[1] - room, p[1] + room) {
                let b = &self.list[i];
                if b.pitched() {
                    continue; // (it is over one, or under one)
                }
                let s = if b.framed() { Some(b.solids(false)) } else { None };
                for k in 0..s.map(|s| s.count).unwrap_or(b.parts()) {
                    let c = match &s {
                        Some(s) => b.solid(&s.list[k]),
                        None => b.part(k),
                    };
                    if p[2] <= c.z0 - room || p[2] >= c.z1 + room {
                        continue;
                    }
                    let (mut u, mut v) = b.local(p[0], p[1]);
                    if push_rect(&mut u, &mut v, room, &c) {
                        let q = b.world(u, v);
                        p[0] = q.0;
                        p[1] = q.1;
                    }
                }
            }
        }
    }

    // Those within r of (x, y), for what asks for obstacles (World::obstacles_near).
    pub fn obstacles(&self, x: f64, y: f64, r: f64, out: &mut Vec<Obstacle>) {
        for i in self.pick(x - r, x + r, y - r, y + r) {
            let b = &self.list[i];
            let far = r + SPAN;
            if (b.x - x) * (b.x - x) + (b.y - y) * (b.y - y) <= far * far {
                if b.framed() {
                    b.obstacles(out);
                } else {
                    out.push(b.obstacle());
                }
            }
        }
        for (_id, o) in self.camp.iter() {
            let far = r + o.reach();
            if (o.x - x) * (o.x - x) + (o.y - y) * (o.y - y) <= far * far {
                out.push(*o);
            }
        }
    }

    // Is a block that begins at z this high above the ground?
    pub fn is_over(z: f64, ground: f64) -> bool {
        z - ground > OVERHEAD
    }

    // ---- drawing --------------------------------------------------------------------------------------------------------

    // All in view of (x, y), in renderer units about the origin (ox, oy).
    pub fn draw(&self, x: f64, y: f64, ox: f64, oy: f64, out: &mut Batch) {
        if self.list.len() == 0 {
            return;
        }
        let was = out.mat;
        for i in 0..self.list.len() {
            let b = &self.list[i];
            let far = (b.x - x).abs().max((b.y - y).abs());
            if far < FAR && b.framed() {
                frames::draw(self, i, ox, oy, far < NEAR, out);
            } else if far < FAR {
                draw_one(b, ox, oy, far < NEAR, i, out);
            }
        }
        out.mat = was;
    }
}

fn shade(c: Color, k: f64) -> Color {
    let f = |v: u8| -> u8 { ((v as f64) * k).max(0.0).min(255.0) as u8 };
    Color::rgb(f(c.r), f(c.g), f(c.b))
}

// A piece of the face `side` of the box `c`: from (s0, h0) to (s1, h1) of it, 0 to 1 along and up (or across, for the top).
fn face(b: &Built, c: &Block, side: u8, s0: f64, s1: f64, h0: f64, h1: f64, out_by: f64, ox: f64, oy: f64, col: Color, out: &mut Batch) {
    let mix = |p: f64, q: f64, t: f64| -> f64 { p + (q - p) * t };
    let at = |s: f64, h: f64| -> [f64; 3] {
        match side {
            EAST => [c.a1 + out_by, mix(c.f0, c.f1, s), mix(c.z0, c.z1, h)],
            WEST => [c.a0 - out_by, mix(c.f0, c.f1, s), mix(c.z0, c.z1, h)],
            NORTH => [mix(c.a0, c.a1, s), c.f1 + out_by, mix(c.z0, c.z1, h)],
            SOUTH => [mix(c.a0, c.a1, s), c.f0 - out_by, mix(c.z0, c.z1, h)],
            TOP => [mix(c.a0, c.a1, s), mix(c.f0, c.f1, h), c.z1 + out_by],
            _ => [mix(c.a0, c.a1, s), mix(c.f0, c.f1, h), c.z0 - out_by],
        }
    };
    let put = |p: [f64; 3]| {
        let (x, y) = b.world(p[0], p[1]);
        pt(x - ox, p[2], y - oy)
    };
    let inside = put([(c.a0 + c.a1) * 0.5, (c.f0 + c.f1) * 0.5, (c.z0 + c.z1) * 0.5]);
    quad_pts(out, put(at(s0, h0)), put(at(s1, h0)), put(at(s1, h1)), put(at(s0, h1)), inside, col);
}

fn draw_one(b: &Built, ox: f64, oy: f64, near: bool, seed: usize, out: &mut Batch) {
    let metal = b.kind == building::METAL;
    out.mat = if metal { MAT_ENAMEL } else { MAT_WOOD };
    // the more it has been beaten the darker it is
    let worn = 0.55 + 0.45 * b.left.max(0.0).min(1.0);
    let col = shade(if metal { Color::rgb(126, 134, 142) } else { Color::rgb(166, 122, 74) }, worn);
    if b.kind == STAIRS {
        const LIP: f64 = 2.2;
        for k in 0..STEPS {
            let mut c = b.part(k);
            if near {
                // a board on each step, that stands out over the one below; under it the body, darker
                let mut lid = c;
                lid.z0 = c.z1 - LIP;
                match b.turn {
                    EAST => lid.a0 -= 1.4,
                    NORTH => lid.f0 -= 1.4,
                    WEST => lid.a1 += 1.4,
                    _ => lid.f1 += 1.4,
                }
                for side in 0..6u8 {
                    if side != b.turn {
                        face(b, &lid, side, 0.0, 1.0, 0.0, 1.0, 0.0, ox, oy, shade(col, if side == TOP { 1.08 } else { 0.98 }), out);
                    }
                }
                c.z1 -= LIP;
            }
            for side in 0..if near { 4u8 } else { 5 } {
                if side == b.turn && (k > 0 || b.hid & (1 << side) != 0) {
                    continue; // (the back is one face, that of the first step's box up to its height and the rest above it)
                }
                if side < 4 && side != b.turn {
                    // each step's own strip above the one below it
                    c.z0 = if k == 0 { b.foot } else { b.part(k - 1).z1 };
                } else {
                    c.z1 = b.part(k).z1;
                }
                let tone = if side == TOP { 1.05 } else if (side + 2) % 4 == b.turn { 0.8 } else { 0.92 };
                face(b, &c, side, 0.0, 1.0, 0.0, 1.0, 0.0, ox, oy, shade(col, tone), out);
                c.z0 = b.foot;
                if near {
                    c.z1 = b.part(k).z1 - LIP;
                }
            }
        }
        if b.hid & (1 << b.turn) == 0 {
            let mut c = b.part(STEPS - 1);
            c.z0 = b.part(0).z1;
            face(b, &c, b.turn, 0.0, 1.0, 0.0, 1.0, 0.0, ox, oy, shade(col, 0.92), out);
        }
        return;
    }
    let c = b.part(0);
    for side in 0..6u8 {
        if b.hid & (1 << side) != 0 || (side == UNDER && !b.over && b.foot < b.z) {
            continue;
        }
        if !near {
            face(b, &c, side, 0.0, 1.0, 0.0, 1.0, 0.0, ox, oy, col, out);
        } else if metal {
            // a sheet with a raised panel
            face(b, &c, side, 0.0, 1.0, 0.0, 1.0, 0.0, ox, oy, shade(col, 0.72), out);
            face(b, &c, side, 0.1, 0.9, 0.1, 0.9, 0.5, ox, oy, col, out);
        } else {
            // three planks, no two alike
            for k in 0..3 {
                let tone = 0.88 + 0.06 * (((seed * 7 + side as usize * 5 + k * 3) % 5) as f64);
                face(b, &c, side, 0.0, 1.0, (k as f64) / 3.0, ((k + 1) as f64) / 3.0, 0.0, ox, oy, shade(col, tone), out);
            }
        }
    }
}

// The edges of a block that is not there yet, as thin bars.
pub fn outline(b: &Built, ox: f64, oy: f64, col: Color, out: &mut Batch) {
    const W: f64 = 0.7;
    let s = if b.framed() { Some(b.solids(true)) } else { None };
    for n in 0..s.map(|s| s.count).unwrap_or(b.parts()) {
        let c = match &s {
            Some(s) => b.solid(&s.list[n]),
            None => b.part(n),
        };
        let (lo, hi) = ([c.a0, c.f0, b.z.max(c.z0)], [c.a1, c.f1, c.z1]);
        for axis in 0..3 {
            for k in 0..4 {
                let (p, q) = ((axis + 1) % 3, (axis + 2) % 3);
                let mut from = lo;
                let mut to = hi;
                let one = if k & 1 == 0 { lo[p] } else { hi[p] };
                let two = if k & 2 == 0 { lo[q] } else { hi[q] };
                from[p] = one - W;
                to[p] = one + W;
                from[q] = two - W;
                to[q] = two + W;
                let bar = Block::new(from[0], to[0], from[1], to[1], from[2], to[2]);
                for side in 0..6u8 {
                    face(b, &bar, side, 0.0, 1.0, 0.0, 1.0, 0.0, ox, oy, col, out);
                }
            }
        }
    }
}
