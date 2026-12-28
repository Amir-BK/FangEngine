// cellways - the zombies' way through what a player has built outdoors (blocks.rs, the pieces of survival::framing): in at a door that is
// open, round a wall that stands alone, up its stairs. A town house's rooms are known from its plan; a house of one's own has none, but its
// floors and walls lie on tiles. So the tiles it takes up, and two more all round, are the places to walk between, one for each floor that
// is there, and how far each is from whom they are after is worked out once and serves them all. A shut door or a wall is a way too, as
// long as beating it down would take: so where all is shut they go to what gives soonest, and break that (survive_foes.rs). And where no
// way leads up to somebody, they beat the walls that hold up what that one stands on. Nothing here runs until such a piece stands.

use crate::blocks::{Blocks, Built};
use crate::housewalk::STEP_UP;
use crate::obstacle::Obstacle;
use crate::survive_raise::Grid;
use crate::world::World;
use survival::building::SIDE;
use survival::framing::{self, DECK};

const MARGIN: i32 = 2; // tiles round what is built
const MOST: i32 = 48; // tiles each way
const FROM: f64 = 1200.0; // who is farther off goes straight
const LOOK: usize = 12; // tiles ahead that may be gone to straight
const SLACK: f64 = 2.0; // one passes this much closer than one's size: whoever stands against a wall is not in it
const BODY: f64 = 12.0; // the biggest of them
const TALL: f64 = 58.0; // and how high the tallest: there is no place under less
const LEVELS: usize = 8; // heights looked at over a tile
const STEEP: f64 = 20.0; // from a tile to the next: stairs, which are gone up one by one
const TREAD: f64 = 10.0; // more than they rise in an eighth of a tile
const MAPS: usize = 6;
const GOALS: usize = 4;
const FAR: u32 = 1 << 30; // no way
const STEP: u32 = 16; // from a tile to the next; the way outside is measured in the same,
const BEATS: f64 = 40.0; // and so is what is in the way, for each it bears: a walker goes two or three tiles in the time of a blow
const ASKEW: f64 = 16.0; // one so far from the middle of a piece still stands before it
const WAYS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

// A place to stand: over a tile, at the height z.
#[derive(Clone, Copy)]
struct Place {
    tile: usize,
    z: f64,
    free: bool,
}

// From a place to one over the next tile: which, what it costs (STEP, or more where something has to be broken), and what that is.
#[derive(Clone, Copy)]
struct Edge {
    to: usize,
    cost: u32,
    bar: Option<usize>,
    gate: Option<usize>, // a doorway there that is open, or has no door: nothing to be broken, but it may hold up a floor
}

impl Edge {
    // What it takes to bring down what stands there, and what that is.
    fn beaten(&self, world: &World) -> Option<(u32, usize)> {
        self.bar.or(self.gate).map(|i| (STEP + (world.blocks.list[i].holds() * BEATS) as u32, i))
    }
}

// A piece between the open and somebody indoors, that can be beaten down to get in.
#[derive(Clone, Copy)]
pub struct Breach {
    pub at: [f64; 3],
    pub from: (f64, f64), // the middle of the tile it is beaten on from,
    pub holds: f64,       // what it bears,
    pub on: f64,          // and how far it is on from there, what is in the way there too
}

// How far each place is from one goal.
struct Goal {
    at: (i32, i32),
    on: usize, // the place, if it is one of them
    dist: Vec<u32>,
    breaches: Option<(bool, Vec<Breach>)>, // the ways in there from the open, once they were asked for
    props: Vec<(usize, usize)>, // no way leads there: from these places, that way, a wall is beaten that holds it up
}

// The tiles about one house.
struct Map {
    stamp: u64,
    g: Grid,
    lo: (i32, i32),
    wide: i32,
    high: i32,
    places: Vec<Place>,
    over: Vec<Vec<usize>>, // the places over each tile, from the top
    ways: Vec<[Option<Edge>; 4]>,
    back: Vec<Vec<(usize, usize)>>, // who comes to each: from where, and by which of WAYS
    goals: Vec<Goal>,
}

pub struct Cells {
    maps: Vec<Map>,
}

fn tile_of(v: f64) -> i32 {
    (v / SIDE).round() as i32
}

// What stands together with the piece that this grid was laid by, and is as high as `top`: the tiles from the first to the last, and how high it
// all is. The box grows as long as something is next to it.
pub(crate) fn reaches(world: &World, g: &Grid, top: f64) -> ((i32, i32), (i32, i32), f64) {
    let (mut lo, mut hi) = ((0, 0), (0, 0));
    let mut top = top;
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
            if h.0 - l.0 + 1 + 2 * MARGIN <= MOST && h.1 - l.1 + 1 + 2 * MARGIN <= MOST {
                top = top.max(b.top());
                if l != lo || h != hi {
                    lo = l;
                    hi = h;
                    grew = true;
                }
            }
        }
    }
    (lo, hi, top)
}

impl Map {
    fn new(world: &World, first: &Built, near: &mut Vec<Obstacle>) -> Map {
        let g = Grid::of(first);
        let (lo, hi, top) = reaches(world, &g, first.top());
        let lo = (lo.0 - MARGIN, lo.1 - MARGIN);
        let (wide, high) = (hi.0 + MARGIN - lo.0 + 1, hi.1 + MARGIN - lo.1 + 1);
        let mut m = Map { stamp: world.blocks.stamp, g: g, lo: lo, wide: wide, high: high, places: Vec::new(), over: Vec::new(), ways: Vec::new(), back: Vec::new(), goals: Vec::new() };
        for n in 0..(wide * high) as usize {
            m.stand_over(world, n, top + 1.0, near);
        }
        for n in 0..m.places.len() {
            let mut ways = [None; 4];
            for k in 0..4 {
                ways[k] = m.edge(world, n, k);
            }
            m.ways.push(ways);
        }
        for _n in 0..m.places.len() {
            m.back.push(Vec::new());
        }
        for n in 0..m.places.len() {
            for k in 0..4 {
                if let Some(e) = m.ways[n][k] {
                    m.back[e.to].push((n, k));
                }
            }
        }
        m
    }

    // The places over tile `n`, from the height `top` down.
    fn stand_over(&mut self, world: &World, n: usize, top: f64, near: &mut Vec<Obstacle>) {
        let p = self.middle_of(n);
        let mut mine = Vec::new();
        let mut z = world.stand(p.0, p.1, top);
        let mut lid = 1.0e9; // the underside of what is over it
        for _k in 0..LEVELS {
            if lid - z >= TALL {
                let (mut x, mut y) = p;
                world.collide_circle(&mut x, &mut y, BODY - SLACK, z, near);
                let free = (x - p.0) * (x - p.0) + (y - p.1) * (y - p.1) < 36.0;
                mine.push(self.places.len());
                self.places.push(Place { tile: n, z: z, free: free });
            }
            lid = match world.blocks.flight_at(p.0, p.1, z) {
                Some(f) => f.foot,
                None => z - DECK,
            };
            let under = world.stand(p.0, p.1, lid - 1.0 - STEP_UP);
            if under > lid - 0.5 {
                break;
            }
            z = under;
        }
        self.over.push(mine);
    }

    // The way from place `n` over the next tile that way, walked as one would walk it.
    fn edge(&self, world: &World, n: usize, k: usize) -> Option<Edge> {
        let from = self.places[n];
        let next = self.beside(from.tile, k)?;
        if !from.free {
            return None;
        }
        let level = self.over[next].iter().copied().find(|o| (self.places[*o].z - from.z).abs() < 1.0);
        let (p, q) = (self.middle_of(from.tile), self.middle_of(next));
        let plain = |x: f64, y: f64, z: f64| world.blocks.flight_at(x, y, z).is_none();
        let to = match level.filter(|_o| plain(p.0, p.1, from.z) && plain(q.0, q.1, from.z)) {
            Some(o) => o,
            None => {
                let mut z = from.z;
                let mut on_stairs = !plain(p.0, p.1, z);
                for s in 1..9 {
                    let t = (s as f64) / 8.0;
                    let (x, y) = (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
                    let next = world.stand(x, y, z);
                    if (next - z).abs() > TREAD && (on_stairs || !plain(x, y, next)) {
                        return None; // (stairs are gone up from their foot and left at their head, not from the side)
                    }
                    on_stairs = !plain(x, y, next);
                    z = next;
                }
                self.over[next].iter().copied().find(|o| (self.places[*o].z - z).abs() < 2.0)?
            }
        };
        if !self.places[to].free {
            return None;
        }
        let bar = world.blocks.barrier(p, q, from.z.max(self.places[to].z), BODY - SLACK).map(|b| b.1);
        let mid = ((p.0 + q.0) * 0.5, (p.1 + q.1) * 0.5);
        let open = |i: &usize| framing::kind_of(world.blocks.list[*i].kind) == framing::DOORWAY && world.blocks.list[*i].framed() && world.blocks.list[*i].has(mid.0, mid.1) && (world.blocks.list[*i].z - from.z).abs() < STEP_UP;
        let gate = if bar.is_some() { None } else { world.blocks.pick(mid.0, mid.0, mid.1, mid.1).into_iter().find(|i| open(i)) };
        Some(Edge { to: to, cost: STEP + bar.map(|i| (world.blocks.list[i].holds() * BEATS) as u32).unwrap_or(0), bar: bar, gate: gate })
    }

    fn index(&self, c: (i32, i32)) -> Option<usize> {
        let (i, j) = (c.0 - self.lo.0, c.1 - self.lo.1);
        if i < 0 || j < 0 || i >= self.wide || j >= self.high { None } else { Some((j * self.wide + i) as usize) }
    }

    fn tile(&self, n: usize) -> (i32, i32) {
        (self.lo.0 + (n as i32) % self.wide, self.lo.1 + (n as i32) / self.wide)
    }

    fn middle_of(&self, tile: usize) -> (f64, f64) {
        let c = self.tile(tile);
        self.g.world((c.0 as f64) * SIDE, (c.1 as f64) * SIDE)
    }

    // The middle of the tile a place is over.
    fn middle(&self, n: usize) -> (f64, f64) {
        self.middle_of(self.places[n].tile)
    }

    fn beside(&self, tile: usize, k: usize) -> Option<usize> {
        let c = self.tile(tile);
        self.index((c.0 + WAYS[k].0, c.1 + WAYS[k].1))
    }

    fn rim(&self, n: usize) -> bool {
        let c = self.tile(self.places[n].tile);
        c.0 == self.lo.0 || c.1 == self.lo.1 || c.0 == self.lo.0 + self.wide - 1 || c.1 == self.lo.1 + self.high - 1
    }

    fn tile_at(&self, x: f64, y: f64) -> (i32, i32) {
        let (u, v) = self.g.local(x, y);
        (tile_of(u), tile_of(v))
    }

    // The place somebody at (x, y, z) is at.
    fn place_at(&self, x: f64, y: f64, z: f64) -> Option<usize> {
        let mut best = 1.0e9;
        let mut found = None;
        for n in self.over[self.index(self.tile_at(x, y))?].iter() {
            let off = (self.places[*n].z - z).abs();
            if off < best {
                best = off;
                found = Some(*n);
            }
        }
        found
    }

    // How far off place `n` is from (x, y), as a bird flies.
    fn off(&self, n: usize, x: f64, y: f64) -> u32 {
        let p = self.middle(n);
        (((p.0 - x) * (p.0 - x) + (p.1 - y) * (p.1 - y)).sqrt() / SIDE * (STEP as f64)) as u32
    }

    // Is a piece of this house between place `n` and (x, y)?
    fn between(&self, world: &World, n: usize, x: f64, y: f64) -> bool {
        match world.blocks.barrier(self.middle(n), (x, y), self.places[n].z, BODY - SLACK) {
            Some((_t, i)) => self.index(self.tile_at(world.blocks.list[i].x, world.blocks.list[i].y)).is_some(),
            None => false,
        }
    }

    // On from these places to all others.
    fn spread(&self, dist: &mut Vec<u32>, from: Vec<usize>) {
        let mut next = from;
        while next.len() > 0 {
            let mut after: Vec<usize> = Vec::new();
            for n in next.iter() {
                for (o, k) in self.back[*n].iter() {
                    if let Some(e) = self.ways[*o][*k] {
                        if dist[*n] + e.cost < dist[*o] {
                            dist[*o] = dist[*n] + e.cost;
                            after.push(*o);
                        }
                    }
                }
            }
            next = after;
        }
    }

    // The distances to a goal: which of `goals` has them.
    fn goal(&mut self, world: &World, to: [f64; 3]) -> usize {
        let at = self.tile_at(to[0], to[1]);
        let on = self.place_at(to[0], to[1], to[2]);
        let which = on.unwrap_or(usize::MAX);
        if let Some(k) = self.goals.iter().position(|g| g.at == at && g.on == which) {
            return k;
        }
        let mut dist = vec![FAR; self.places.len()];
        let mut props = Vec::new();
        match on {
            Some(n) => {
                dist[n] = 0;
                self.spread(&mut dist, vec![n]);
                if !(0..self.places.len()).any(|n| self.rim(n) && dist[n] < FAR) {
                    // nobody gets up there: what holds it up is brought down
                    let walls = world.props_of(to);
                    let mut next = Vec::new();
                    for n in 0..self.places.len() {
                        for k in 0..4 {
                            if let Some((cost, _i)) = self.ways[n][k].and_then(|e| e.beaten(world)).filter(|b| walls.contains(&b.1)) {
                                if cost < dist[n] {
                                    dist[n] = cost;
                                    props.retain(|p: &(usize, usize)| p.0 != n);
                                    props.push((n, k));
                                    next.push(n);
                                }
                            }
                        }
                    }
                    self.spread(&mut dist, next);
                    let last = &dist;
                    props.retain(|p| self.ways[p.0][p.1].and_then(|e| e.beaten(world)).map_or(false, |b| b.0 == last[p.0]));
                }
            }
            // outside of all this: one goes on straight from every tile of the rim from which nothing of this house is in the way, so not from
            // behind it
            None => {
                let mut next = Vec::new();
                for n in 0..self.places.len() {
                    if self.rim(n) && !self.between(world, n, to[0], to[1]) {
                        dist[n] = self.off(n, to[0], to[1]);
                        next.push(n);
                    }
                }
                self.spread(&mut dist, next);
            }
        }
        if self.goals.len() >= GOALS {
            self.goals.remove(0);
        }
        self.goals.push(Goal { at: at, on: which, dist: dist, breaches: None, props: props });
        self.goals.len() - 1
    }
}

impl Map {
    // Can one walk in to goal `k` from the open, and what could be beaten down to get to it?
    fn breaches(&self, world: &World, k: usize) -> (bool, Vec<Breach>) {
        let goal = &self.goals[k];
        let mut open = vec![false; self.places.len()];
        let mut next: Vec<usize> = (0..self.places.len()).filter(|n| self.rim(*n) && self.places[*n].free).collect();
        next.iter().for_each(|n| open[*n] = true);
        let mut out: Vec<Breach> = Vec::new();
        while let Some(n) = next.pop() {
            for e in self.ways[n].iter().flatten() {
                if e.bar.is_none() {
                    if !open[e.to] {
                        open[e.to] = true;
                        next.push(e.to);
                    }
                    continue;
                }
                let b = match e.bar {
                    Some(i) if goal.dist[e.to] < FAR => &world.blocks.list[i],
                    _ => continue,
                };
                let on = goal.dist[e.to] as f64 / STEP as f64 * SIDE;
                let c = Breach { at: [b.x, b.y, b.z], from: self.middle(n), holds: b.holds(), on: on };
                match out.iter_mut().find(|o| o.at == c.at) {
                    Some(o) if on < o.on => *o = c,
                    Some(_) => {}
                    None => out.push(c),
                }
            }
        }
        (goal.on >= open.len() || open[goal.on], out)
    }
}

impl Cells {
    // Can one walk in from the open to somebody at `to` in a house that is built, and what could be beaten down to get in?
    pub fn breaches(&mut self, world: &World, to: [f64; 3], near: &mut Vec<Obstacle>) -> (bool, Vec<Breach>) {
        let first = match world.blocks.under_foot(to[0], to[1], to[2]).or_else(|| world.blocks.room_over(to[0], to[1], to[2] + 30.0).map(|i| world.blocks.list[i])) {
            Some(b) => b,
            None => return (true, Vec::new()),
        };
        let m = self.map_about(world, &first, near);
        let m = &mut self.maps[m];
        let k = m.goal(world, to);
        if m.goals[k].breaches.is_none() {
            m.goals[k].breaches = Some(m.breaches(world, k));
        }
        m.goals[k].breaches.clone().unwrap_or((true, Vec::new()))
    }

    // The map of the tiles about this piece, by its number.
    fn map_about(&mut self, world: &World, first: &Built, near: &mut Vec<Obstacle>) -> usize {
        let stamp = world.blocks.stamp;
        self.maps.retain(|m| m.stamp == stamp);
        match self.maps.iter().position(|m| m.g.fits(first) && m.index(m.tile_at(first.x, first.y)).is_some()) {
            Some(k) => k,
            None => {
                if self.maps.len() >= MAPS {
                    self.maps.remove(0);
                }
                self.maps.push(Map::new(world, first, near));
                self.maps.len() - 1
            }
        }
    }

    pub fn new() -> Cells {
        Cells { maps: Vec::new() }
    }

    pub fn clear(&mut self) {
        self.maps.clear();
    }

    // Where one of size r goes next from `from` to get to `to`, whether it has to break what is there, and which piece, if that is not in its
    // way: an open doorway that holds up the floor of whom it is after. None: straight on, as nothing built is
    // between, or no way leads there.
    pub fn way(&mut self, world: &World, from: [f64; 3], to: [f64; 3], r: f64, near: &mut Vec<Obstacle>) -> Option<(f64, f64, bool, Option<usize>)> {
        if !world.blocks.framed || (from[0] - to[0]).abs() > FROM || (from[1] - to[1]).abs() > FROM {
            return None;
        }
        let r = r - SLACK;
        let p = (from[0], from[1]);
        let straight = |blocks: &Blocks, q: (f64, f64), z: f64| blocks.barrier(p, q, z, r);
        let first = match straight(&world.blocks, (to[0], to[1]), from[2]) {
            Some((_t, i)) => world.blocks.list[i],
            // nothing between, but one of the two is on a floor over or under the other, or there is a hole in it between them
            None if (to[2] - from[2]).abs() > STEP_UP * 0.5 || !world.unbroken(p, (to[0], to[1]), from[2]) => world.blocks.under_foot(to[0], to[1], to[2]).or_else(|| world.blocks.under_foot(p.0, p.1, from[2]))?,
            None => return None,
        };
        let m = self.map_about(world, &first, near);
        let m = &mut self.maps[m];
        let k = m.goal(world, to);
        let dist = &m.goals[k].dist;
        let props = &m.goals[k].props;
        let here = match m.place_at(p.0, p.1, from[2]) {
            Some(n) => n,
            None => {
                // from outside: to the tile of the rim by which it is nearest, of those it can go to straight
                let mut best = FAR;
                let mut by = None;
                for n in 0..m.places.len() {
                    if m.rim(n) && dist[n] < FAR {
                        let long = dist[n] + m.off(n, p.0, p.1);
                        if long < best && straight(&world.blocks, m.middle(n), m.places[n].z).is_none() {
                            best = long;
                            by = Some(n);
                        }
                    }
                }
                return by.map(|n| m.middle(n)).map(|q| (q.0, q.1, false, None));
            }
        };
        if dist[here] >= FAR || dist[here] == 0 {
            return None;
        }
        // along the tiles, as far ahead as it can go straight
        let mut n = here;
        let mut found = None;
        for _step in 0..LOOK {
            let mut on = props.iter().find(|p| p.0 == n).map(|p| p.1);
            let beaten = on.is_some();
            if !beaten {
                let mut least = FAR;
                for k in 0..4 {
                    if let Some(e) = m.ways[n][k] {
                        if dist[e.to] < dist[n] && dist[e.to] + e.cost < least {
                            least = dist[e.to] + e.cost;
                            on = Some(k);
                        }
                    }
                }
            }
            let e = match on.and_then(|k| m.ways[n][k]) {
                Some(e) => e,
                None => break,
            };
            let o = e.to;
            if e.bar.is_some() {
                // something is to be broken: up to it, and then against it
                let (a, b) = (m.middle(n), m.middle(o));
                let aside = ((p.0 - a.0) * (b.1 - a.1) - (p.1 - a.1) * (b.0 - a.0)).abs() / SIDE;
                if n == here && aside < ASKEW {
                    return Some((b.0, b.1, true, None));
                }
                break;
            }
            if beaten {
                if n == here {
                    let (a, b) = (m.middle(n), m.middle(o));
                    return Some(((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5, true, e.gate));
                }
                break;
            }
            let steep = (m.places[o].z - m.places[n].z).abs() > STEEP;
            if steep && n != here {
                break;
            }
            n = o;
            if steep || (straight(&world.blocks, m.middle(n), m.places[n].z.max(from[2])).is_none() && world.unbroken(p, m.middle(n), from[2])) {
                found = Some(n);
            } else if found.is_some() {
                break;
            }
            if steep {
                break;
            }
        }
        // (askew before an opening: first to the middle of the tile it is on)
        let q = m.middle(found.unwrap_or(here));
        if found.is_none() && (q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1) < 9.0 {
            return None;
        }
        Some((q.0, q.1, false, None))
    }
}
