// cellways - the zombies' way through what a player has built outdoors (blocks.rs, the pieces of survival::framing): in at a door that is
// open, round a wall that stands alone. A town house's rooms are known from its plan; a house of one's own has none, but its floors and
// walls lie on tiles. So the tiles it takes up, and two more all round, are the places to walk between, and how far each is from whom
// they are after is worked out once and serves them all. A shut door or a wall is a way too, as long as beating it down would take: so
// where all is shut they go to what gives soonest, and break that (survive_foes.rs). Nothing here runs until such a piece stands.

use crate::blocks::{Blocks, Built};
use crate::housewalk::STEP_UP;
use crate::obstacle::Obstacle;
use crate::survive_raise::Grid;
use crate::world::World;
use survival::building::SIDE;

const MARGIN: i32 = 2; // tiles round what is built
const MOST: i32 = 48; // tiles each way
const FROM: f64 = 1200.0; // who is farther off goes straight
const LOOK: usize = 12; // tiles ahead that may be gone to straight
const SLACK: f64 = 2.0; // one passes this much closer than one's size: whoever stands against a wall is not in it
const BODY: f64 = 12.0; // the biggest of them
const MAPS: usize = 6;
const GOALS: usize = 4;
const FAR: u32 = 1 << 30; // no way
const STEP: u32 = 16; // from a tile to the next; the way outside is measured in the same,
const BEATS: f64 = 40.0; // and so is what is in the way, for each it bears: a walker goes two or three tiles in the time of a blow
const ASKEW: f64 = 16.0; // one so far from the middle of a piece still stands before it
const WAYS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

// How far each tile is from one goal.
struct Goal {
    at: (i32, i32),
    dist: Vec<u32>,
}

// The tiles about one house.
struct Map {
    stamp: u64,
    g: Grid,
    lo: (i32, i32),
    wide: i32,
    high: i32,
    floor: Vec<f64>, // the height one stands at on each
    cost: Vec<[u32; 4]>, // what each of WAYS from it to the next costs: STEP, or more where something has to be broken; FAR: there is none
    goals: Vec<Goal>,
}

pub struct Cells {
    maps: Vec<Map>,
}

fn tile_of(v: f64) -> i32 {
    (v / SIDE).round() as i32
}

impl Map {
    fn new(world: &World, first: &Built, near: &mut Vec<Obstacle>) -> Map {
        let g = Grid::of(first);
        // what stands together with it: the box grows as long as something is next to it
        let (mut lo, mut hi) = ((0, 0), (0, 0));
        let mut top = first.z;
        let mut grew = true;
        while grew {
            grew = false;
            for b in world.blocks.list.iter().filter(|b| b.framed()) {
                let (u, v) = g.local(b.x, b.y);
                let (i0, i1) = (((u - 1.0) / SIDE).round() as i32, ((u + 1.0) / SIDE).round() as i32);
                let (j0, j1) = (((v - 1.0) / SIDE).round() as i32, ((v + 1.0) / SIDE).round() as i32);
                if i1 < lo.0 - 1 || i0 > hi.0 + 1 || j1 < lo.1 - 1 || j0 > hi.1 + 1 {
                    continue;
                }
                let (l, h) = ((lo.0.min(i0), lo.1.min(j0)), (hi.0.max(i1), hi.1.max(j1)));
                if (l != lo || h != hi) && h.0 - l.0 + 1 + 2 * MARGIN <= MOST && h.1 - l.1 + 1 + 2 * MARGIN <= MOST {
                    lo = l;
                    hi = h;
                    top = top.max(b.z);
                    grew = true;
                }
            }
        }
        let lo = (lo.0 - MARGIN, lo.1 - MARGIN);
        let (wide, high) = (hi.0 + MARGIN - lo.0 + 1, hi.1 + MARGIN - lo.1 + 1);
        let mut m = Map { stamp: world.blocks.stamp, g: g, lo: lo, wide: wide, high: high, floor: Vec::new(), cost: Vec::new(), goals: Vec::new() };
        let mut free: Vec<bool> = Vec::new();
        for n in 0..m.count() {
            let p = m.middle(n);
            let z = world.stand(p.0, p.1, top + 1.0);
            let (mut x, mut y) = p;
            world.collide_circle(&mut x, &mut y, BODY - SLACK, z, near);
            free.push((x - p.0) * (x - p.0) + (y - p.1) * (y - p.1) < 36.0);
            m.floor.push(z);
        }
        for n in 0..m.count() {
            let mut cost = [FAR; 4];
            for k in 0..4 {
                if let Some(o) = m.beside(n, k) {
                    let (a, b) = (m.floor[n], m.floor[o]);
                    if free[n] && free[o] && b - a <= STEP_UP {
                        cost[k] = STEP + match world.blocks.barrier(m.middle(n), m.middle(o), a.max(b), BODY - SLACK) {
                            Some((_t, i)) => (world.blocks.list[i].holds() * BEATS) as u32,
                            None => 0,
                        };
                    }
                }
            }
            m.cost.push(cost);
        }
        m
    }

    fn count(&self) -> usize {
        (self.wide * self.high) as usize
    }

    fn index(&self, c: (i32, i32)) -> Option<usize> {
        let (i, j) = (c.0 - self.lo.0, c.1 - self.lo.1);
        if i < 0 || j < 0 || i >= self.wide || j >= self.high { None } else { Some((j * self.wide + i) as usize) }
    }

    fn tile(&self, n: usize) -> (i32, i32) {
        (self.lo.0 + (n as i32) % self.wide, self.lo.1 + (n as i32) / self.wide)
    }

    fn middle(&self, n: usize) -> (f64, f64) {
        let c = self.tile(n);
        self.g.world((c.0 as f64) * SIDE, (c.1 as f64) * SIDE)
    }

    fn beside(&self, n: usize, k: usize) -> Option<usize> {
        let c = self.tile(n);
        self.index((c.0 + WAYS[k].0, c.1 + WAYS[k].1))
    }

    fn rim(&self, n: usize) -> bool {
        let c = self.tile(n);
        c.0 == self.lo.0 || c.1 == self.lo.1 || c.0 == self.lo.0 + self.wide - 1 || c.1 == self.lo.1 + self.high - 1
    }

    fn tile_at(&self, x: f64, y: f64) -> (i32, i32) {
        let (u, v) = self.g.local(x, y);
        (tile_of(u), tile_of(v))
    }

    // How far off tile `n` is from (x, y), as a bird flies.
    fn off(&self, n: usize, x: f64, y: f64) -> u32 {
        let p = self.middle(n);
        (((p.0 - x) * (p.0 - x) + (p.1 - y) * (p.1 - y)).sqrt() / SIDE * (STEP as f64)) as u32
    }

    // Is a piece of this house between tile `n` and (x, y)?
    fn between(&self, world: &World, n: usize, x: f64, y: f64) -> bool {
        match world.blocks.barrier(self.middle(n), (x, y), self.floor[n], BODY - SLACK) {
            Some((_t, i)) => self.index(self.tile_at(world.blocks.list[i].x, world.blocks.list[i].y)).is_some(),
            None => false,
        }
    }

    // The distances to a goal: which of `goals` has them.
    fn goal(&mut self, world: &World, x: f64, y: f64) -> usize {
        let at = self.tile_at(x, y);
        if let Some(k) = self.goals.iter().position(|g| g.at == at) {
            return k;
        }
        let mut dist = vec![FAR; self.count()];
        let mut next: Vec<usize> = Vec::new();
        match self.index(at) {
            Some(n) => {
                dist[n] = 0;
                next.push(n);
            }
            // outside of all this: one goes on straight from every tile of the rim from which nothing of this house is in the way, so not from
            // behind it
            None => {
                for n in 0..self.count() {
                    if self.rim(n) && !self.between(world, n, x, y) {
                        dist[n] = self.off(n, x, y);
                        next.push(n);
                    }
                }
            }
        }
        while next.len() > 0 {
            let mut after: Vec<usize> = Vec::new();
            for n in next.iter() {
                for k in 0..4 {
                    // (who comes from `o` goes the other way over the same edge)
                    if let Some(o) = self.beside(*n, k) {
                        let cost = self.cost[o][(k + 2) % 4];
                        if cost < FAR && dist[*n] + cost < dist[o] {
                            dist[o] = dist[*n] + cost;
                            after.push(o);
                        }
                    }
                }
            }
            next = after;
        }
        if self.goals.len() >= GOALS {
            self.goals.remove(0);
        }
        self.goals.push(Goal { at: at, dist: dist });
        self.goals.len() - 1
    }
}

impl Cells {
    pub fn new() -> Cells {
        Cells { maps: Vec::new() }
    }

    pub fn clear(&mut self) {
        self.maps.clear();
    }

    // Where one of size r goes next from `from` to get to `to`, and whether it has to break what is there. None: straight on, as nothing built is
    // between, or no way leads there.
    pub fn way(&mut self, world: &World, from: [f64; 3], to: [f64; 3], r: f64, near: &mut Vec<Obstacle>) -> Option<(f64, f64, bool)> {
        if !world.blocks.framed || (from[0] - to[0]).abs() > FROM || (from[1] - to[1]).abs() > FROM {
            return None;
        }
        let r = r - SLACK;
        let p = (from[0], from[1]);
        let straight = |blocks: &Blocks, q: (f64, f64), z: f64| blocks.barrier(p, q, z, r);
        let (_t, i) = straight(&world.blocks, (to[0], to[1]), from[2])?;
        let first = world.blocks.list[i];
        let stamp = world.blocks.stamp;
        self.maps.retain(|m| m.stamp == stamp);
        let own = self.maps.iter().position(|m| m.g.fits(&first) && m.index(m.tile_at(first.x, first.y)).is_some());
        let m = match own {
            Some(k) => k,
            None => {
                if self.maps.len() >= MAPS {
                    self.maps.remove(0);
                }
                self.maps.push(Map::new(world, &first, near));
                self.maps.len() - 1
            }
        };
        let m = &mut self.maps[m];
        let k = m.goal(world, to[0], to[1]);
        let dist = &m.goals[k].dist;
        let here = match m.index(m.tile_at(p.0, p.1)) {
            Some(n) => n,
            None => {
                // from outside: to the tile of the rim by which it is nearest, of those it can go to straight
                let mut best = FAR;
                let mut by = None;
                for n in 0..m.count() {
                    if m.rim(n) && dist[n] < FAR {
                        let long = dist[n] + m.off(n, p.0, p.1);
                        if long < best && straight(&world.blocks, m.middle(n), m.floor[n]).is_none() {
                            best = long;
                            by = Some(n);
                        }
                    }
                }
                return by.map(|n| m.middle(n)).map(|q| (q.0, q.1, false));
            }
        };
        if dist[here] >= FAR {
            return None;
        }
        // along the tiles, as far ahead as it can go straight
        let mut n = here;
        let mut found = None;
        for _step in 0..LOOK {
            let mut on = None;
            let mut least = FAR;
            for k in 0..4 {
                if let Some(o) = m.beside(n, k).filter(|_o| m.cost[n][k] < FAR) {
                    if dist[o] < dist[n] && dist[o] + m.cost[n][k] < least {
                        least = dist[o] + m.cost[n][k];
                        on = Some((o, k));
                    }
                }
            }
            let (o, k) = match on {
                Some(v) => v,
                None => break,
            };
            if m.cost[n][k] > STEP {
                // something is to be broken: up to it, and then against it
                let (a, b) = (m.middle(n), m.middle(o));
                let aside = ((p.0 - a.0) * (b.1 - a.1) - (p.1 - a.1) * (b.0 - a.0)).abs() / SIDE;
                if n == here && aside < ASKEW {
                    return Some((b.0, b.1, true));
                }
                break;
            }
            n = o;
            if straight(&world.blocks, m.middle(n), m.floor[n].max(from[2])).is_none() {
                found = Some(n);
            } else if found.is_some() {
                break;
            }
        }
        // (askew before an opening: first to the middle of the tile it is on)
        let q = m.middle(found.unwrap_or(here));
        if found.is_none() && (q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1) < 9.0 {
            return None;
        }
        Some((q.0, q.1, false))
    }
}
