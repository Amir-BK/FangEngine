// survive_ownsiege - a siege of a house that the player has built (survive_course.rs has its course, the same as for a town's): what of it is
// "in the house", and where its zombies strike. A town's house has its doors, windows and walls in a plan; here cellways.rs knows what stands
// between the open and whoever is inside. Who tries goes to a piece that has not been tried, an assault goes for a few places that lie apart,
// and as soon as one can walk in somewhere they all do. How they beat on a piece is survive_foes.rs' and survive_raise.rs' as ever.

use survival::building::SIDE;
use survival::door;
use survival::foe;
use survival::framing::HIGH;
use survival::siege;

use crate::cellways::{self, Breach};
use crate::survive::Survival;
use crate::survive_course::{Course, Home, STORM, TRY};
use crate::survive_foes::{Zombie, WAY_KEEP};
use crate::survive_raise::Grid;
use crate::world::World;

const APART: f64 = 60.0; // between two places that an assault goes for: panels side by side are one place
const BEFORE: f64 = 40.0; // who is so near the piece it goes for walks up against it
const UNDER: f64 = 12.0; // one may stand so much lower than the floor and be in the house

fn flat(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).sqrt()
}

// The piece that one goes for, and where it is beaten on from.
#[derive(Clone, Copy, PartialEq)]
pub struct Target {
    pub at: [f64; 3],
    pub from: (f64, f64),
}

// A built house as it was when the siege began. A wall that is broken makes no difference to who is in it, a floor and roof that are gone do.
pub struct OwnHouse {
    pub(crate) g: Grid,
    rooms: Vec<(i32, i32)>, // the tiles that had a room over them
    pub floor: f64,
}

impl OwnHouse {
    // The one whose room (x, y, z) is in, and its footprint in its own frame: a0, a1, f0, f1.
    pub fn of(world: &World, x: f64, y: f64, z: f64) -> Option<(OwnHouse, [f64; 4])> {
        let first = world.blocks.list[world.blocks.room_over(x, y, z + 30.0)?];
        let g = Grid::of(&first);
        let (lo, hi, _top) = cellways::reaches(world, &g, first.top());
        let mut rooms: Vec<(i32, i32)> = Vec::new();
        let mut floor = first.z - HIGH;
        let mut foot = [1.0e9f64, -1.0e9, 1.0e9, -1.0e9];
        for (i, b) in world.blocks.list.iter().enumerate() {
            let (u, v) = g.local(b.x, b.y);
            let c = ((u / SIDE).round() as i32, (v / SIDE).round() as i32);
            if !world.blocks.over_room(i) || c.0 < lo.0 || c.0 > hi.0 || c.1 < lo.1 || c.1 > hi.1 {
                continue;
            }
            floor = floor.min(b.z - HIGH);
            foot = [foot[0].min(u - SIDE * 0.5), foot[1].max(u + SIDE * 0.5), foot[2].min(v - SIDE * 0.5), foot[3].max(v + SIDE * 0.5)];
            if !rooms.contains(&c) {
                rooms.push(c);
            }
        }
        if rooms.is_empty() { None } else { Some((OwnHouse { g: g, rooms: rooms, floor: floor }, foot)) }
    }

    pub fn holds(&self, world: &World, x: f64, y: f64, z: f64) -> bool {
        let (u, v) = self.g.local(x, y);
        let c = ((u / SIDE).round() as i32, (v / SIDE).round() as i32);
        self.rooms.contains(&c) && z > self.floor - UNDER && (world.blocks.under_foot(x, y, z).is_some() || world.blocks.covered(x, y, z + 30.0))
    }
}

// What a way in costs one that stands at (x, y).
fn price(b: &Breach, x: f64, y: f64, there: u32) -> f64 {
    siege::price(flat(x, y, b.from.0, b.from.1) + b.on, b.holds / door::blow(foe::WALKER).0, siege::HOLE, there)
}

fn target_of(b: &Breach) -> Target {
    Target { at: b.at, from: b.from }
}

impl Survival {
    // The 2 to 4 places an assault of the siege goes for: the cheapest from where they are, no two side by side.
    pub(crate) fn own_storm(&mut self, c: &mut Course, world: &World, from: (f64, f64), n: usize) {
        c.goes.clear();
        if !matches!(c.of, Home::Own(_)) {
            return;
        }
        let p = self.player;
        let (_open, ways) = self.foes.cells.breaches(world, [p.x, p.y, p.z], &mut self.scratch);
        let mut all: Vec<(f64, usize)> = ways.iter().enumerate().map(|(k, b)| (price(b, from.0, from.1, 0), k)).collect();
        all.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
        for (_cost, k) in all.iter() {
            let t = target_of(&ways[*k]);
            if c.goes.len() < n && c.goes.iter().all(|o| flat(o.at[0], o.at[1], t.at[0], t.at[1]) >= APART) {
                c.goes.push(t);
            }
        }
    }

    // Each step: who of them goes for which piece. Nobody does who can walk in, or is in.
    pub(crate) fn own_targets(&mut self, c: &mut Course, world: &World) {
        if !matches!(c.of, Home::Own(_)) || !c.home || c.rules.followed {
            return;
        }
        if c.members.iter().all(|e| e.order != TRY && e.order != STORM) {
            return;
        }
        let p = self.player;
        let (open, ways) = self.foes.cells.breaches(world, [p.x, p.y, p.z], &mut self.scratch);
        let stands = |t: &Target| ways.iter().any(|b| b.at == t.at);
        c.goes.retain(|t| stands(t));
        if c.goes.is_empty() && !open && c.members.iter().any(|e| e.order == STORM) {
            // (all of them have given way, and still nobody can get to him)
            let mid = c.mid;
            self.own_storm(c, world, mid, siege::places(c.members.len()));
        }
        for i in 0..c.members.len() {
            let e = c.members[i];
            let at = match self.foes.list.iter().find(|z| z.id == e.id) {
                Some(z) => (z.x, z.y, z.z),
                None => continue,
            };
            let had = e.target;
            let still = had.filter(|t| stands(t));
            if e.order == TRY && had.is_some() && still.is_none() {
                // it has given way under it: that one goes on in
                c.members[i].order = STORM;
                c.members[i].target = None;
                continue;
            }
            if (e.order != TRY && e.order != STORM) || (e.order == STORM && open) || c.inside(world, at.0, at.1, at.2) {
                c.members[i].target = None;
                continue;
            }
            c.members[i].target = still;
            if still.is_some() {
                continue;
            }
            let mut best = 1.0e12;
            let mut pick = None;
            for b in ways.iter() {
                let t = target_of(b);
                if e.order == TRY && c.tried_at.iter().any(|q| flat(q[0], q[1], t.at[0], t.at[1]) < APART) || e.order == STORM && !c.goes.contains(&t) {
                    continue;
                }
                let there = c.members.iter().filter(|o| o.target == Some(t)).count() as u32;
                let cost = price(b, at.0, at.1, there);
                if cost < best {
                    best = cost;
                    pick = Some(t);
                }
            }
            c.members[i].target = pick;
            if e.order == TRY {
                if let Some(t) = pick {
                    c.tried_at.push(t.at);
                }
            }
        }
    }

    // Where zombie `z` goes next to get at that piece, and the piece once it can be beaten on.
    pub(crate) fn own_way(&mut self, world: &World, z: &mut Zombie, t: &Target, r: f64) -> (f64, f64, Option<usize>) {
        if let Some(i) = world.blocks.at(t.at[0], t.at[1], t.at[2]) {
            let b = &world.blocks.list[i];
            let (u, v) = b.local(z.x, z.y);
            let (_, side) = b.local(t.from.0, t.from.1);
            if u.abs() <= SIDE * 0.75 && v.abs() <= BEFORE && v * side > 0.0 {
                let near = u.abs() <= SIDE * 0.5 + r && v.abs() - b.half() <= r + door::BASH_TOUCH;
                let q = b.world(u.max(-SIDE * 0.3).min(SIDE * 0.3), 0.0);
                z.way_t = 0.0;
                return (q.0, q.1, if near { Some(i) } else { None });
            }
        }
        if z.way_t <= 0.0 || flat(z.x, z.y, z.way_x, z.way_y) < 8.0 {
            let ground = world.footing(t.from.0, t.from.1);
            let way = self.foes.cells.way(world, [z.x, z.y, z.z], [t.from.0, t.from.1, ground], r, &mut self.scratch);
            let (x, y) = way.map_or(t.from, |w| (w.0, w.1));
            z.way_x = x;
            z.way_y = y;
            z.way_t = WAY_KEEP;
        }
        (z.way_x, z.way_y, None)
    }
}
