// blocks - what the player has built: cubes of planks or metal and flights of steps (survival::building). Here is their geometry: walkers
// stand on them and are stopped by them, they stop sight, shots, cars and the camera, and they are drawn. Placing them is survive_build.rs.
// With none built every question is answered at once and nothing in the world is other than it was.
//
// A block has its own frame: its middle (x, y) and the unit axis u = (ux, uy), v = (-uy, ux). Those that touch share one.

use fang::batch::{Batch, MAT_ENAMEL, MAT_WOOD};
use fang::color::Color;
use survival::building::{self, DOOR, SIDE, STAIRS, WINDOW};
use survival::door;

use crate::housewalk::{enter_box, push_rect, Block, STEP_UP};
use crate::obstacle::{Obstacle, KIND_BLOCK};
use crate::shapes::{pt, quad_pts};

const HALF: f64 = SIDE * 0.5;
const SPAN: f64 = 29.0; // the farthest a block reaches from its middle
const TALL: f64 = 58.0; // a walker's head: what starts lower than this above the feet is in its way
const BIN: f64 = 160.0; // blocks are found by the squares of this side they are in
const BINS: usize = 256;
const SEAM: f64 = 0.01; // so that no line slips through between two that touch
const STEPS: usize = 4; // of a flight
const NEAR: f64 = 900.0; // planks are drawn one by one within this
const FAR: f64 = 4500.0; // and nothing beyond this
// Of a door and a window, whose way through is along their turn, from -HALF, the side the builder stood at:
const POST: f64 = 3.0; // the posts beside a door,
const HEAD: f64 = 6.0; // the ceiling over it and the board over a window,
const SILL: f64 = 5.0; // the board under a window
const CHEEK: f64 = 4.0; // and those beside it
const LEAF: f64 = 3.0; // how thick a door is
const IN_REACH: f64 = 80.0; // a door is worked from this near to its middle
const OVERHEAD: f64 = 50.0; // one that starts this high above the ground lets cars through

// The sides of a block, as bits of `hid` and as what a ray meets.
pub const EAST: u8 = 0; // +u
pub const NORTH: u8 = 1; // +v
pub const WEST: u8 = 2;
pub const SOUTH: u8 = 3;
pub const TOP: u8 = 4;
pub const UNDER: u8 = 5;

#[derive(Clone, Copy)]
pub struct Built {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub ux: f64,
    pub uy: f64,
    pub z: f64,    // its bottom; its top is SIDE above, or as building::tall() says
    pub foot: f64, // how far down it is made: to the ground, where that falls away a little under it
    pub turn: u8,  // the side a flight goes up to: EAST ..= SOUTH
    pub over: bool, // well above the ground: a car goes under it
    pub left: f64, // of its strength, 1 to 0
    pub hid: u8,   // the sides that another block covers
    pub open: bool, // a door that stands open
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
        self.z + building::tall(self.kind)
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
        if self.kind != STAIRS {
            return self.top();
        }
        self.z + (self.along(u, v) + HALF).max(0.0).min(SIDE)
    }

    // Its solid parts, (u, v) as (a, f): one, or one for each step.
    pub fn parts(&self) -> usize {
        if self.kind == STAIRS || self.kind == DOOR || self.kind == WINDOW { STEPS } else { 1 }
    }

    // A box from p0 to p1 along the way through it and from s0 to s1 across.
    fn across(&self, p0: f64, p1: f64, s0: f64, s1: f64, z0: f64, z1: f64) -> Block {
        match self.turn {
            EAST => Block::new(p0, p1, s0, s1, z0, z1),
            NORTH => Block::new(s0, s1, p0, p1, z0, z1),
            WEST => Block::new(-p1, -p0, s0, s1, z0, z1),
            _ => Block::new(s0, s1, -p1, -p0, z0, z1),
        }
    }

    // Of a door the leaf, the two posts and the ceiling; of a window the sill, the cheeks and the head.
    fn framed(&self, k: usize) -> Block {
        let (top, side) = (self.top(), if k == 1 { -1.0 } else { 1.0 });
        if self.kind == WINDOW {
            return match k {
                0 => self.across(-HALF, HALF, -HALF, HALF, self.foot, self.z + SILL),
                3 => self.across(-HALF, HALF, -HALF, HALF, top - HEAD, top),
                _ => self.across(-HALF, HALF, (side * HALF).min(side * (HALF - CHEEK)), (side * HALF).max(side * (HALF - CHEEK)), self.z + SILL, top - HEAD),
            };
        }
        let (front, inner) = (-HALF + LEAF + 1.0, HALF - POST);
        match k {
            0 if self.open => self.across(front, front + 2.0 * inner, -inner, -inner + LEAF, self.foot, top - HEAD),
            0 => self.across(-HALF + 0.5, -HALF + 0.5 + LEAF, -inner, inner, self.foot, top - HEAD),
            3 => self.across(-HALF, HALF, -HALF, HALF, top - HEAD, top),
            _ => self.across(-HALF, front, (side * HALF).min(side * inner), (side * HALF).max(side * inner), self.foot, top - HEAD),
        }
    }

    // What of it is in a walker's way whose feet are at z: the part `k` of a door, else (k = 0) the whole.
    fn wall(&self, k: usize, z: f64) -> Option<Block> {
        if self.kind == DOOR {
            let c = self.framed(k);
            return if c.z0 < z + TALL && c.z1 > z + STEP_UP { Some(c) } else { None };
        }
        if k == 0 { Some(Block::new(-HALF, HALF, -HALF, HALF, self.foot, self.top())) } else { None }
    }

    // Does it fill its place, so that nothing is to be seen of what is behind it?
    fn full(&self) -> bool {
        self.kind != STAIRS && self.kind != DOOR && self.kind != WINDOW
    }

    pub fn part(&self, k: usize) -> Block {
        if self.kind == DOOR || self.kind == WINDOW {
            return self.framed(k);
        }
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
        u.abs() <= HALF && v.abs() <= HALF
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
        let z = if side == TOP { self.top() } else if side == UNDER { self.z - SIDE } else { self.z };
        (x, y, z)
    }

    // Do two of them take up the same space? (Touching is not that.)
    pub fn meets(&self, o: &Built) -> bool {
        if self.z + 1.0 > o.top() || o.z + 1.0 > self.top() {
            return false;
        }
        let (dx, dy) = (o.x - self.x, o.y - self.y);
        // two squares: apart if they are along one of the four axes
        for a in [(self.ux, self.uy), (-self.uy, self.ux), (o.ux, o.uy), (-o.uy, o.ux)] {
            let one = HALF * ((self.ux * a.0 + self.uy * a.1).abs() + (-self.uy * a.0 + self.ux * a.1).abs());
            let two = HALF * ((o.ux * a.0 + o.uy * a.1).abs() + (-o.uy * a.0 + o.ux * a.1).abs());
            if (dx * a.0 + dy * a.1).abs() > one + two - 1.0 {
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
}

pub struct Blocks {
    pub list: Vec<Built>,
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
        Blocks { list: Vec::new(), bins: Vec::new() }
    }

    pub fn any(&self) -> bool {
        self.list.len() > 0
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.bins.clear();
    }

    // Puts one there: is there room for it?
    pub fn add(&mut self, b: Built) -> bool {
        if self.list.len() >= building::MOST || self.taken(&b) {
            return false;
        }
        self.list.push(b);
        self.sort(b.x, b.y);
        true
    }

    pub fn remove(&mut self, i: usize) -> Built {
        let b = self.list.remove(i);
        self.sort(b.x, b.y);
        b
    }

    // All of these at once, where nothing is built (what was kept: they had room).
    pub fn fill(&mut self, all: Vec<Built>) {
        self.list = all;
        self.list.truncate(building::MOST);
        self.squares();
        for i in 0..self.list.len() {
            self.cover(i);
        }
    }

    // After a change at (x, y): the squares, and which sides are covered there.
    fn sort(&mut self, x: f64, y: f64) {
        self.squares();
        for i in self.pick(x - SIDE, x + SIDE, y - SIDE, y + SIDE) {
            self.cover(i);
        }
    }

    fn squares(&mut self) {
        self.bins.clear();
        for _n in 0..BINS {
            self.bins.push(Vec::new());
        }
        for i in 0..self.list.len() {
            let b = bin_of(square(self.list[i].x), square(self.list[i].y));
            self.bins[b].push(i as u16);
        }
    }

    fn cover(&mut self, i: usize) {
        let b = self.list[i];
        let mut hid = 0;
        for side in 0..6u8 {
            let (x, y, z) = b.beside(side);
            if let Some(k) = self.at(x, y, z) {
                // (one that is turned, a flight, a door and a window leave something to see)
                if self.list[k].full() && (self.list[k].ux - b.ux).abs() + (self.list[k].uy - b.uy).abs() < 0.01 {
                    hid |= 1 << side;
                }
            }
        }
        self.list[i].hid = hid;
    }

    // Those that may reach into the rectangle.
    fn pick(&self, x0: f64, x1: f64, y0: f64, y1: f64) -> Vec<usize> {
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

    // Is one of them within `far` of (x, y) in plan?
    pub fn within(&self, x: f64, y: f64, far: f64) -> bool {
        self.list.iter().any(|b| (b.x - x) * (b.x - x) + (b.y - y) * (b.y - y) < far * far)
    }

    // The nearest one to (x, y) within `far` in plan that is about at the height z.
    pub fn nearest(&self, x: f64, y: f64, z: f64, far: f64) -> Option<usize> {
        let mut best = far * far;
        let mut found = None;
        for i in self.pick(x - far, x + far, y - far, y + far) {
            let b = &self.list[i];
            let d = (b.x - x) * (b.x - x) + (b.y - y) * (b.y - y);
            if d < best && (b.z - z).abs() < far {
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
            if u.abs() > HALF || v.abs() > HALF {
                continue;
            }
            let h = b.height(u, v);
            if h <= z + STEP_UP && (best.is_none() || h > best.unwrap_or(0.0)) {
                best = Some(h);
            }
        }
        best
    }

    // Is a walker with its feet at z stopped by the block, whose nearest point to it is (u, v)?
    fn stops(b: &Built, u: f64, v: f64, z: f64) -> bool {
        b.foot < z + TALL && b.height(u, v) > z + STEP_UP
    }

    // Pushes a disc of radius r out of them. True if it moved.
    pub fn push(&self, x: &mut f64, y: &mut f64, r: f64, z: f64) -> bool {
        let mut moved = false;
        for i in self.pick(*x - r, *x + r, *y - r, *y + r) {
            let b = &self.list[i];
            for k in 0..STEPS {
                let c = match b.wall(k, z) {
                    Some(c) => c,
                    None => continue,
                };
                let (mut u, mut v) = b.local(*x, *y);
                if !Blocks::stops(b, u.max(-HALF).min(HALF), v.max(-HALF).min(HALF), z) {
                    continue;
                }
                if push_rect(&mut u, &mut v, r, &c) {
                    let p = b.world(u, v);
                    *x = p.0;
                    *y = p.1;
                    moved = true;
                }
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
            let (mut nu, mut nv) = (u.max(-HALF).min(HALF), v.max(-HALF).min(HALF));
            if !Blocks::stops(b, nu, nv, z) || b.open {
                continue;
            }
            if b.kind == DOOR {
                let c = b.framed(0);
                nu = u.max(c.a0).min(c.a1);
                nv = v.max(c.f0).min(c.f1);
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

    // The door that somebody at (x, y), feet at z, who looks along (fx, fy), would open or shut.
    pub fn door_near(&self, x: f64, y: f64, z: f64, fx: f64, fy: f64) -> Option<usize> {
        let mut best = IN_REACH;
        let mut found = None;
        for i in self.pick(x - IN_REACH, x + IN_REACH, y - IN_REACH, y + IN_REACH) {
            let b = &self.list[i];
            if b.kind != DOOR || z + TALL < b.z || z > b.z + SIDE {
                continue;
            }
            let (dx, dy) = (b.x - x, b.y - y);
            let d = (dx * dx + dy * dy).sqrt();
            if d < best && (b.has(x, y) || dx * fx + dy * fy > d * 0.3) {
                best = d;
                found = Some(i);
            }
        }
        found
    }

    // ---- sight, shots and the camera ------------------------------------------------------------------------------------

    // Where the line from p to q first is in one of them grown by `grow`, as a fraction of it, and in which; 2 if in none.
    pub fn enter(&self, p: [f64; 3], q: [f64; 3], grow: f64) -> (f64, usize) {
        let grow = grow.max(SEAM);
        let mut best = 2.0;
        let mut which = 0;
        for i in self.along(p, q) {
            let b = &self.list[i];
            let (pu, pv) = b.local(p[0], p[1]);
            let (qu, qv) = b.local(q[0], q[1]);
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

    // The block a ray from p to q meets first, how far along, and through which side; a flight counts as the whole cube. One that p is
    // in is not met.
    pub fn met(&self, p: [f64; 3], q: [f64; 3]) -> Option<(usize, f64, u8)> {
        let mut best = 1.0;
        let mut found = None;
        for i in self.along(p, q) {
            let b = &self.list[i];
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
                for k in 0..b.parts() {
                    let c = b.part(k);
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
                out.push(b.obstacle());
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
            if far < FAR {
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
        for k in 0..STEPS {
            let mut c = b.part(k);
            for side in 0..5u8 {
                if side == b.turn && (k > 0 || b.hid & (1 << side) != 0) {
                    continue; // (the back is one face, that of the first step's box up to its height and the rest above it)
                }
                if side < 4 && side != b.turn {
                    // each step's own strip above the one below it
                    c.z0 = if k == 0 { b.foot } else { b.part(k - 1).z1 };
                }
                let tone = if side == TOP { 1.05 } else if (side + 2) % 4 == b.turn { 0.8 } else { 0.92 };
                face(b, &c, side, 0.0, 1.0, 0.0, 1.0, 0.0, ox, oy, shade(col, tone), out);
                c.z0 = b.foot;
            }
        }
        if b.hid & (1 << b.turn) == 0 {
            let mut c = b.part(STEPS - 1);
            c.z0 = b.part(0).z1;
            face(b, &c, b.turn, 0.0, 1.0, 0.0, 1.0, 0.0, ox, oy, shade(col, 0.92), out);
        }
        return;
    }
    if !b.full() {
        draw_framed(b, ox, oy, near, col, out);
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

// A door or a window.
fn draw_framed(b: &Built, ox: f64, oy: f64, near: bool, col: Color, out: &mut Batch) {
    for k in 0..STEPS {
        let c = b.part(k);
        let leaf = b.kind == DOOR && k == 0;
        for side in 0..6u8 {
            if side == TOP && k == 3 && b.hid & (1 << TOP) != 0 {
                continue;
            }
            let tone = if side == TOP { 1.05 } else if side == UNDER { 0.7 } else { 0.92 };
            // the broad sides of the leaf: across the way through while it is shut
            let broad = leaf && side < 4 && (side % 2 == b.turn % 2) != b.open;
            if broad && near {
                for n in 0..3 {
                    face(b, &c, side, (n as f64) / 3.0, ((n + 1) as f64) / 3.0, 0.0, 1.0, 0.0, ox, oy, shade(col, if n == 1 { 1.12 } else { 1.2 }), out);
                }
                for h in 0..2 {
                    let at = 0.12 + 0.66 * (h as f64);
                    face(b, &c, side, 0.04, 0.96, at, at + 0.09, 0.4, ox, oy, shade(col, 0.8), out);
                }
                // the knob is at the end away from the hinge
                let end = if b.open { b.turn == EAST || b.turn == NORTH } else { true };
                let at = if end { 0.88 } else { 0.08 };
                face(b, &c, side, at, at + 0.05, 0.5, 0.53, 0.8, ox, oy, Color::rgb(181, 154, 92), out);
            } else {
                face(b, &c, side, 0.0, 1.0, 0.0, 1.0, 0.0, ox, oy, shade(col, if leaf { 1.1 } else { tone }), out);
            }
        }
    }
}

// The edges of a block that is not there yet, as thin bars.
pub fn outline(b: &Built, ox: f64, oy: f64, col: Color, out: &mut Batch) {
    const W: f64 = 0.7;
    for n in 0..b.parts() {
        let c = b.part(n);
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
