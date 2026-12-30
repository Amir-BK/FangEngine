// squadgrid - the ground of a fight in turns (squad.rs, docs/design/squad.md) in squares: where one can stand, how far it is from somebody to everywhere, and the way there. One
// storey: who can go up a stair is not asked. Doors count as open, since whoever comes to one opens it. Knows nobody: the squares that people stand on are handed in.

use crate::housewalk::STEP_UP;
use crate::obstacle::Obstacle;
use crate::world::World;

pub const CELL: f64 = 20.0; // game units
const WIDE: f64 = 12.0; // half of who walks there (BODY_RADIUS)
const UP: f64 = 45.0; // nobody goes higher over the ground than this
const FAR: u32 = 1 << 30;
const OPEN: usize = 32; // the buckets of a search: more than a step costs
const ROUND: [(i32, i32, u32); 8] = [(1, 0, 10), (-1, 0, 10), (0, 1, 10), (0, -1, 10), (1, 1, 14), (1, -1, 14), (-1, 1, 14), (-1, -1, 14)];

pub struct Grid {
    pub x0: f64,
    pub y0: f64,
    pub n: i32, // squares along a side
    pub free: Vec<bool>,
    pub z: Vec<f32>, // the height one stands at there
}

// How far everything is from one square, in tenths of a square, and where from.
pub struct Field {
    pub from: usize,
    pub cost: Vec<u32>,
    back: Vec<u32>,
}

impl Field {
    pub fn reached(&self, i: usize) -> bool {
        self.cost[i] < FAR
    }

    pub fn far(&self, i: usize) -> f64 {
        self.cost[i] as f64 * 0.1 * CELL
    }
}

// The doors round there are opened, or put back as they were, without a sound.
fn doors(world: &mut World, mid: (f64, f64), half: f64, was: &mut Vec<(usize, usize, usize)>, open: bool) {
    if !open {
        for d in was.iter() {
            world.slots[d.0].open[d.1].doors[d.2].open = false;
        }
        return;
    }
    for i in 0..world.slots.len() {
        if !world.slots[i].live {
            continue;
        }
        for h in 0..world.slots[i].open.len() {
            let house = &mut world.slots[i].open[h];
            if (house.cx - mid.0).abs() > half + house.reach || (house.cy - mid.1).abs() > half + house.reach {
                continue;
            }
            for d in 0..house.doors.len() {
                if !house.doors[d].open {
                    house.doors[d].open = true;
                    was.push((i, h, d));
                }
            }
        }
    }
}

impl Grid {
    // The squares round `mid`, `half` units each way: those one gets to on foot from `from`.
    pub fn new(world: &mut World, mid: (f64, f64), half: f64, from: (f64, f64)) -> Grid {
        let n = (2.0 * half / CELL).ceil() as i32;
        let all = (n * n) as usize;
        let mut g = Grid { x0: mid.0 - half, y0: mid.1 - half, n: n, free: vec![false; all], z: vec![0.0; all] };
        let mut was: Vec<(usize, usize, usize)> = Vec::new();
        doors(world, mid, half, &mut was, true);
        let mut near: Vec<Obstacle> = Vec::new();
        let mut seen = vec![false; all];
        let mut list: Vec<usize> = Vec::new();
        if let Some(i) = g.at(from.0, from.1) {
            g.z[i] = world.footing(from.0, from.1) as f32;
            g.free[i] = true;
            seen[i] = true;
            list.push(i);
        }
        let mut k = 0;
        while k < list.len() {
            let i = list[k];
            k += 1;
            let z = g.z[i] as f64;
            let (cx, cy) = (i as i32 % n, i as i32 / n);
            for r in ROUND[0..4].iter() {
                let (ax, ay) = (cx + r.0, cy + r.1);
                if ax < 0 || ay < 0 || ax >= n || ay >= n {
                    continue;
                }
                let j = (ay * n + ax) as usize;
                if seen[j] {
                    continue;
                }
                let (x, y) = g.middle(j);
                let to = world.stand(x, y, z);
                if (to - z).abs() > STEP_UP || to - world.footing(x, y) > UP || world.water_over(x, y) > 20.0 {
                    continue;
                }
                let (mut px, mut py) = (x, y);
                if world.collide_circle(&mut px, &mut py, WIDE, to, &mut near) && (px - x).hypot(py - y) > 1.0 {
                    continue; // (perhaps from another side it is another height)
                }
                seen[j] = true;
                g.free[j] = true;
                g.z[j] = to as f32;
                list.push(j);
            }
        }
        doors(world, mid, half, &mut was, false);
        g
    }

    // Nobody gets through at (x, y), as somebody at `from` has found out.
    pub fn shut(&mut self, x: f64, y: f64, fx: f64, fy: f64) {
        let here = self.at(fx, fy);
        for (dx, dy) in [(0.0, 0.0), (6.0, 0.0), (-6.0, 0.0), (0.0, 6.0), (0.0, -6.0)] {
            if let Some(i) = self.at(x + dx, y + dy) {
                if Some(i) != here {
                    self.free[i] = false;
                }
            }
        }
    }

    pub fn at(&self, x: f64, y: f64) -> Option<usize> {
        let cx = ((x - self.x0) / CELL).floor();
        let cy = ((y - self.y0) / CELL).floor();
        if cx < 0.0 || cy < 0.0 || cx >= self.n as f64 || cy >= self.n as f64 {
            return None;
        }
        Some(cy as usize * self.n as usize + cx as usize)
    }

    pub fn middle(&self, i: usize) -> (f64, f64) {
        let n = self.n as usize;
        (self.x0 + ((i % n) as f64 + 0.5) * CELL, self.y0 + ((i / n) as f64 + 0.5) * CELL)
    }

    pub fn place(&self, i: usize) -> [f64; 3] {
        let p = self.middle(i);
        [p.0, p.1, self.z[i] as f64]
    }

    // The free square nearest to (x, y), no farther than `most` squares, that none of `taken` is near.
    pub fn nearest(&self, x: f64, y: f64, most: i32, taken: &[[f64; 3]]) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut near = 1.0e12;
        let (cx, cy) = (((x - self.x0) / CELL).floor() as i32, ((y - self.y0) / CELL).floor() as i32);
        for dy in -most..most + 1 {
            for dx in -most..most + 1 {
                let (ax, ay) = (cx + dx, cy + dy);
                if ax < 0 || ay < 0 || ax >= self.n || ay >= self.n {
                    continue;
                }
                let i = (ay * self.n + ax) as usize;
                if !self.free[i] {
                    continue;
                }
                let p = self.middle(i);
                let d = (p.0 - x).hypot(p.1 - y);
                if d < near && !taken.iter().any(|t| (t[0] - p.0).hypot(t[1] - p.1) < 1.3 * CELL) {
                    near = d;
                    best = Some(i);
                }
            }
        }
        best
    }

    // How far it is from square `from` to all others, up to `most` units; round the squares that `taken` stand on.
    pub fn field(&self, from: usize, most: f64, taken: &[[f64; 3]]) -> Field {
        let mut f = Field { from: from, cost: vec![FAR; self.free.len()], back: vec![0; self.free.len()] };
        let limit = (most / CELL * 10.0).max(0.0).min(1.0e6) as u32;
        let mut stands: Vec<usize> = Vec::new();
        for t in taken.iter() {
            if let Some(i) = self.at(t[0], t[1]) {
                if i != from {
                    stands.push(i);
                }
            }
        }
        let mut open: Vec<Vec<u32>> = Vec::new();
        for _ in 0..OPEN {
            open.push(Vec::new());
        }
        f.cost[from] = 0;
        open[0].push(from as u32);
        let mut left = 1usize;
        let mut now = 0u32;
        while left > 0 && now <= limit {
            let mut cells = std::mem::replace(&mut open[now as usize % OPEN], Vec::new());
            left -= cells.len();
            for c in cells.iter() {
                let i = *c as usize;
                if f.cost[i] != now {
                    continue;
                }
                let (cx, cy) = (i as i32 % self.n, i as i32 / self.n);
                for r in ROUND.iter() {
                    let (ax, ay) = (cx + r.0, cy + r.1);
                    if ax < 0 || ay < 0 || ax >= self.n || ay >= self.n {
                        continue;
                    }
                    let j = (ay * self.n + ax) as usize;
                    let to = now + r.2;
                    if !self.free[j] || to > limit || f.cost[j] <= to || (self.z[j] - self.z[i]).abs() > STEP_UP as f32 {
                        continue;
                    }
                    // (not over a corner)
                    if r.0 != 0 && r.1 != 0 && (!self.free[(cy * self.n + ax) as usize] || !self.free[(ay * self.n + cx) as usize]) {
                        continue;
                    }
                    if stands.iter().any(|s| *s == j) {
                        continue;
                    }
                    f.cost[j] = to;
                    f.back[j] = i as u32;
                    open[to as usize % OPEN].push(j as u32);
                    left += 1;
                }
            }
            cells.clear();
            now += 1;
        }
        f
    }

    // The way to square `to`, its corners, without the start; empty if there is none.
    pub fn way(&self, f: &Field, to: usize) -> Vec<[f64; 3]> {
        let mut back: Vec<usize> = Vec::new();
        if !f.reached(to) {
            return Vec::new();
        }
        let mut i = to;
        while i != f.from && back.len() < self.free.len() {
            back.push(i);
            i = f.back[i] as usize;
        }
        back.reverse();
        // pulled straight
        let mut out: Vec<[f64; 3]> = Vec::new();
        let mut here = f.from;
        let mut k = 0;
        while k < back.len() {
            let mut last = k;
            let mut j = k + 1;
            while j < back.len() && j < k + 40 {
                if self.straight(here, back[j]) {
                    last = j;
                }
                j += 1;
            }
            here = back[last];
            out.push(self.place(here));
            k = last + 1;
        }
        out
    }

    // Can one walk straight from one square to another?
    fn straight(&self, a: usize, b: usize) -> bool {
        let (p, q) = (self.middle(a), self.middle(b));
        let long = (q.0 - p.0).hypot(q.1 - p.1);
        if long < 1.0 {
            return true;
        }
        let (ux, uy) = ((q.0 - p.0) / long, (q.1 - p.1) / long);
        let steps = (long / 5.0).ceil() as i32;
        for side in [-9.0, 0.0, 9.0] {
            let mut z = self.z[a];
            for k in 0..steps + 1 {
                let t = k as f64 / steps as f64;
                let (x, y) = (p.0 + (q.0 - p.0) * t - uy * side, p.1 + (q.1 - p.1) * t + ux * side);
                match self.at(x, y) {
                    Some(i) if self.free[i] && (self.z[i] - z).abs() <= STEP_UP as f32 => z = self.z[i],
                    _ => return false,
                }
            }
        }
        true
    }
}

// The length of a way from `from`, game units.
pub fn long(from: [f64; 3], way: &[[f64; 3]]) -> f64 {
    let mut sum = 0.0;
    let mut p = from;
    for q in way.iter() {
        sum += (q[0] - p[0]).hypot(q[1] - p[1]);
        p = *q;
    }
    sum
}
