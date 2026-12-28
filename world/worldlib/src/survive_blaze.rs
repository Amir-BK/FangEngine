// survive_blaze - fire that goes from thing to thing (docs/design/destruction.md, "Fire"). What burns is a list of parts: a piece of a house about 130 units wide and
// a storey high, a tree, a length of a felled one, a fence, a cube. Each gets warm from those that burn about it, catches, burns for its time and is used up; then
// what it was goes the way of everything that breaks (survive_harm.rs). Only parts that burn, and what they can reach, are in the list. The numbers are
// survival::blaze's. Fire lives round the player and nowhere else; with nothing alight a world is as it was. Ours, not ZombieGame's.

use survival::bag::{Cell, HANDS};
use survival::blaze;
use survival::breaking;
use survival::crash;
use survival::building;
use survival::camp;
use survival::craft;
use survival::item::{self, ItemId};
use survival::structure;
use worldgen::furnish::{self, Piece};
use worldgen::hash::mixed;

use crate::breakwall::{self, WallHit};
use crate::digest::Mix;
use crate::doors::DoorAt;
use crate::housechange;
use crate::housewalk::{self, to_local, to_world, HouseWalk};
use crate::obstacle::{Obstacle, KIND_BLOCK, KIND_CAMP, KIND_CAR, KIND_LOG, KIND_TRUNK};
use crate::survive::{Blow, EventKind, Step, Survival};
use crate::roofs::RoofHole;
use crate::ruins::Ruin;
use crate::survive_harm::{By, Harmed};
use crate::survive_rounds::WIND_FULL;
use crate::town::HouseSpec;
use crate::world::World;
use crate::wreck::{self, PieceHit};

const TOUCHES: f64 = 6.0; // game units: what is no farther off than this is beside it, and not across a gap
const TURNS: usize = 10; // each part is warmed in one of so many steps
const AGAIN: f64 = 8.0; // seconds after which a part looks again for what is about it (something may have been put there)
const LOOKS: usize = 2; // parts that look in one step
const POOLS: f64 = 0.5; // seconds between two times that burning petrol warms what stands in it
const ENDS: usize = 4; // things that are used up in one step; the others burn a step longer
const WALLS: f64 = 2.0; // seconds between two times that a house loses what has burnt through: its chunk is made again for it
const GLASS: f64 = 10.0; // seconds after which the windows of a part burst
const EMBERS: f64 = 5.0; // seconds what has come down burns on where it lies,
const EMBERS_HIGH: f64 = 12.0; // so high,
const FALLS: f64 = 260.0; // and units a second it falls
const FEET: f64 = 30.0; // so far over or under a thing's height a place is still beside it
const LITTER: f64 = 20.0; // so far out of a tree's crown its needles and twigs lie
const CROWN: f64 = 140.0; // no crown is wider than this with them
const LEFT: f64 = 4000.0; // what burns farther from the player than this goes out
const UNDER: f64 = 20.0; // who has the feet this far under a part's foot can still be in it
const WADES: f64 = 4.0; // water this deep over one's feet puts out who burns
const BEAT: u32 = 30; // steps between two times that what is hot of itself warms what is by it,
const SECOND: u32 = 60; // and between two times that what burns harms cars and sets bottles off
const AFRESH: f64 = 0.5; // seconds between two looks at whether a house's smoke gets out
const HOLDS: f64 = 2.0 / 3.0; // with no more than this share of the columns of its outer walls whole it does not stay,
const HOLES: usize = 2; // nor with so many holes in its roof

// Which thing a part is, with its place.
#[derive(Clone, Copy, PartialEq)]
pub enum What {
    Room { lot_x: f64, lot_y: f64, floor: u8, i: u8, j: u8 }, // of an open house: its storey, and which part of that along the front and from the back on (House)
    Thing { kind: u8, stuff: u8, size: f64 }, // of the world, by its obstacle: a fence, a hedge, a shed, a tree that stands
    Length { x: f64, y: f64, part: u8, k: u8 }, // of a felled tree (logs.rs)
    Block { kind: u8 },              // a cube the player built
    Prop { id: u32 },                // something crafted that stands there
    Board { id: u32 },               // what is nailed over an opening of a house (survive_fortify.rs)
    Heap { lot_x: f64, lot_y: f64, k: u8 }, // of the rubble of a house that came down while it burnt: its lot, and which of its heaps
}

#[derive(Clone, Copy)]
pub struct Part {
    pub what: What,
    pub at: [f64; 3], // the middle of its foot
    pub u: (f64, f64), // the way it is long, a unit vector in plan
    pub half: (f64, f64), // half its length, and half its width
    pub high: f64,
    pub heat: f64,  // while it only gets warm: 0, and at 1 it burns
    pub age: f64,   // seconds since it caught, below 0 before that
    pub lasts: f64, // so many it burns
    pub from: (f64, f64), // where it caught, or will: the place of its plan that got the most warmth
    pub spent: bool, // it burnt out before it came into the list: nothing more goes with it
    pub wet: f64,    // seconds for which it does not catch: water was thrown on it
    rained: f64,     // seconds it has burnt in the rain
    asked: f64,     // its age when it last looked for what is about it
}

impl Part {
    fn new(what: What, at: [f64; 3], u: (f64, f64), half: (f64, f64), high: f64, lasts: f64) -> Part {
        Part { what: what, at: at, u: u, half: half, high: high, heat: 0.0, age: -1.0, lasts: lasts, from: (at[0], at[1]), spent: false, wet: 0.0, rained: 0.0, asked: -2.0 * AGAIN }
    }

    pub fn alight(&self) -> bool {
        self.age >= 0.0 && self.age < self.lasts
    }

    // How high it burns, 0 to 1.
    pub fn vigour(&self) -> f64 {
        blaze::vigour(self.age, self.lasts)
    }

    pub fn is(&self, p: &Part) -> bool {
        // (a wall that has lost its planks meanwhile is the same wall)
        let same = self.what == p.what || matches!((self.what, p.what), (What::Block { .. }, What::Block { .. }));
        same && (self.at[0] - p.at[0]).abs() < 0.01 && (self.at[1] - p.at[1]).abs() < 0.01 && (self.at[2] - p.at[2]).abs() < 0.01
    }

    // From its middle to its edge, the way (ex, ey).
    fn edge(&self, ex: f64, ey: f64) -> f64 {
        (ex * self.u.0 + ey * self.u.1).abs() * self.half.0 + (ey * self.u.0 - ex * self.u.1).abs() * self.half.1
    }

    // How far a place is from its edge, in plan; 0 in it.
    pub fn off(&self, x: f64, y: f64) -> f64 {
        let (dx, dy) = (x - self.at[0], y - self.at[1]);
        let a = ((dx * self.u.0 + dy * self.u.1).abs() - self.half.0).max(0.0);
        let b = ((dy * self.u.0 - dx * self.u.1).abs() - self.half.1).max(0.0);
        (a * a + b * b).sqrt()
    }

    // The place of its plan that is nearest to another.
    pub fn nearest(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (x - self.at[0], y - self.at[1]);
        let a = (dx * self.u.0 + dy * self.u.1).max(-self.half.0).min(self.half.0);
        let b = (dy * self.u.0 - dx * self.u.1).max(-self.half.1).min(self.half.1);
        (self.at[0] + a * self.u.0 - b * self.u.1, self.at[1] + a * self.u.1 + b * self.u.0)
    }

    // Is it in flames at this place of the plan, or within `beside` of it? They go out from where it caught, and are all over it while it burns at half its
    // height or more: so much of its length and width as this is, from there.
    pub fn flames(&self, x: f64, y: f64, beside: f64) -> bool {
        if !self.alight() || self.off(x, y) > beside {
            return false;
        }
        let most = 2.0 * (self.half.0 * self.half.0 + self.half.1 * self.half.1).sqrt();
        let (dx, dy) = (x - self.from.0, y - self.from.1);
        (dx * dx + dy * dy).sqrt() <= beside + most * self.spread()
    }

    // Is who stands with the feet at (x, y, z) in its flames? A house is not in flames all over at once: there is a way past them.
    pub fn sears(&self, x: f64, y: f64, z: f64) -> bool {
        if !self.alight() || z < self.at[2] - UNDER || z >= self.at[2] + self.high {
            return false;
        }
        match self.what {
            What::Room { .. } | What::Heap { .. } => self.flames(x, y, 0.0),
            What::Thing { stuff: breaking::TREE, .. } => (x - self.at[0]) * (x - self.at[0]) + (y - self.at[1]) * (y - self.at[1]) <= blaze::SEARS_BY_TREE * blaze::SEARS_BY_TREE,
            _ => self.flames(x, y, blaze::SEARS_BY),
        }
    }

    // How far they have got, as a share of the way across it: 0 to 1.
    pub fn spread(&self) -> f64 {
        (self.vigour() * 2.0).min(1.0)
    }

    // Does the height z go with it?
    pub fn at_height(&self, z: f64) -> bool {
        z > self.at[2] - FEET && z < self.at[2] + self.high + FEET
    }

    fn is_tree(&self) -> bool {
        matches!(self.what, What::Thing { stuff: breaking::TREE, .. })
    }

    fn stuff(&self) -> u8 {
        match self.what {
            What::Thing { stuff, .. } => stuff,
            What::Room { .. } => breaking::PARTITION,
            _ => breaking::PLANKS,
        }
    }

    fn lot(&self) -> Option<(f64, f64)> {
        match self.what {
            What::Room { lot_x, lot_y, .. } => Some((lot_x, lot_y)),
            _ => None,
        }
    }
}

// A house that burns or gets warm. Its parts are `along` its front times `deep` times its storeys.
#[derive(Clone, Copy)]
pub struct House {
    pub spec: HouseSpec,
    pub along: u8,
    pub deep: u8,
    pub storeys: u8,
    pub wooden: bool, // its walls burn through, and it comes down; of another only what is inside burns
    pub smoke: f64,   // how thick the smoke is in it, 0 to 1: on the lowest storey that burns and on those above
    pub low: u8,      // which that is,
    pub low_z: f64,   // and the height of its floor
    pub airy: bool,   // so much of its walls or roof is open that no smoke stays
    told: bool,       // the player has been told to get down
    walls: f64,       // seconds until it loses what has burnt through,
    roofed: u8,       // how often its roof has been burnt open,
    swept: bool,      // and whether it has lost what it was to since the last of it went out
}

impl House {
    pub fn new(h: &HouseWalk) -> House {
        let along = ((h.a1 - h.a0) / blaze::ROOM).round().max(1.0).min(200.0) as u8;
        let deep = ((h.f1 - h.f0) / blaze::ROOM).round().max(1.0).min(200.0) as u8;
        House { spec: h.spec, along: along, deep: deep, storeys: h.storeys.min(200) as u8, wooden: breakwall::outer_stuff(&h.spec) == Some(breaking::SIDING), smoke: 0.0, low: 0, low_z: 0.0, airy: false, told: false, walls: WALLS, roofed: 0, swept: false }
    }

    fn is(&self, lot: (f64, f64)) -> bool {
        self.spec.lcx == lot.0 && self.spec.lcy == lot.1
    }

    // Has this part a side to the open?
    fn outer(&self, i: u8, j: u8) -> bool {
        i == 0 || j == 0 || i + 1 == self.along || j + 1 == self.deep
    }

    // Where in the grid a place of the house's own frame is.
    pub fn cell(&self, h: &HouseWalk, a: f64, f: f64) -> (u8, u8) {
        let i = ((a - h.a0) / (h.a1 - h.a0) * self.along as f64).floor().max(0.0).min(self.along as f64 - 1.0);
        let j = ((f - h.f0) / (h.f1 - h.f0) * self.deep as f64).floor().max(0.0).min(self.deep as f64 - 1.0);
        (i as u8, j as u8)
    }

    // All its parts, cold.
    fn parts(&self, h: &HouseWalk, out: &mut Vec<Part>) {
        let s = &self.spec;
        let (w, d) = ((h.a1 - h.a0) / self.along as f64, (h.f1 - h.f0) / self.deep as f64);
        for floor in 0..self.storeys {
            let z = h.floor_z(floor as usize);
            let high = h.ceil_z(floor as usize) - z;
            for j in 0..self.deep {
                for i in 0..self.along {
                    let (x, y) = to_world(s, h.a0 + (i as f64 + 0.5) * w, h.f0 + (j as f64 + 0.5) * d);
                    let what = What::Room { lot_x: s.lcx, lot_y: s.lcy, floor: floor, i: i, j: j };
                    out.push(Part::new(what, [x, y, z], (-s.fy, s.fx), (w * 0.5, d * 0.5), high, blaze::HOUSE));
                }
            }
        }
    }
}

pub struct Blaze {
    pub parts: Vec<Part>,
    pub houses: Vec<House>,
    pub held: Option<([f64; 2], f64)>, // the wind's strength, as a vector, and the rain that a check holds; None: the weather's
    turn: usize,
    pools: f64,
    tick: u32,
    airs: f64,         // seconds until the next look at whether smoke gets out
    choke: f64,        // seconds the player has stood in smoke since it last took health,
    others: f64,       // and the same clock for everybody who is not the player
    clock: f64,        // seconds of the game,
    trees: Vec<f64>,   // when the trees that caught in the last hour of them did,
    felling: f64,      // and seconds until those that have burnt out go
    pub douse: Option<Part>, // the burning part that E would throw water on, if it would do nothing else
    near: Vec<Part>, // (kept between steps for its room)
}

impl Blaze {
    pub fn new() -> Blaze {
        Blaze { parts: Vec::new(), houses: Vec::new(), held: None, turn: 0, pools: 0.0, tick: 0, airs: 0.0, choke: 0.0, others: 0.0, clock: 0.0, trees: Vec::new(), felling: 0.0, douse: None, near: Vec::new() }
    }

    pub fn any(&self) -> bool {
        !self.parts.is_empty()
    }

    // How many trees burn.
    pub fn trees_alight(&self) -> usize {
        self.parts.iter().filter(|p| p.alight() && p.is_tree()).count()
    }

    // How many parts burn.
    pub fn alight(&self) -> usize {
        self.parts.iter().filter(|p| p.alight()).count()
    }

    // The middle of a part in whose flames one stands with the feet at (x, y, z).
    pub fn sears(&self, x: f64, y: f64, z: f64) -> Option<[f64; 3]> {
        self.parts.iter().find(|p| p.sears(x, y, z)).map(|p| p.at)
    }

    // The thick smoke of a house about who stands with the feet at (x, y, z).
    pub fn smoke_at(&self, x: f64, y: f64, z: f64) -> Option<usize> {
        self.houses.iter().position(|h| h.smoke >= blaze::THICK && z > h.low_z - UNDER && z < h.spec.top() - 10.0 && housechange::over(&h.spec, x, y, 0.0))
    }

    // How many parts of the house of this lot burn.
    pub fn alight_in(&self, lot: (f64, f64)) -> usize {
        self.parts.iter().filter(|p| p.alight() && p.lot() == Some(lot)).count()
    }

    // Is (x, y) in a house with a part alight, or by its walls?
    pub fn burns_at(&self, x: f64, y: f64) -> bool {
        self.houses.iter().any(|h| housechange::over(&h.spec, x, y, 10.0) && self.alight_in((h.spec.lcx, h.spec.lcy)) > 0)
    }

    pub fn house(&self, lot: (f64, f64)) -> Option<&House> {
        self.houses.iter().find(|h| h.is(lot))
    }

    // For Game::fingerprint. (Nothing while nothing burns or is warm.)
    pub(crate) fn mix(&self, m: &mut Mix) {
        for p in self.parts.iter() {
            if p.heat > 0.0 || p.age >= 0.0 {
                m.long(p.at[0]);
                m.long(p.at[1]);
                m.long(p.at[2]);
                m.long(p.heat);
                m.long(p.age);
            }
            if p.wet > 0.0 || p.rained > 0.0 {
                m.long(p.wet);
                m.long(p.rained);
            }
        }
        if !self.trees.is_empty() {
            m.long(self.trees.len() as f64);
        }
        for h in self.houses.iter() {
            if h.smoke > 0.0 {
                m.long(h.smoke);
            }
        }
    }

    // Which of the list this one is; it joins it if it is not there.
    fn place_of(&mut self, p: &Part) -> usize {
        match self.parts.iter().position(|q| q.is(p)) {
            Some(n) => n,
            None => {
                self.parts.push(*p);
                self.parts.len() - 1
            }
        }
    }

    // How many houses have a part alight, and is this one of them?
    fn houses_alight(&self, lot: (f64, f64)) -> (usize, bool) {
        let mut n = 0;
        let mut this = false;
        for h in self.houses.iter() {
            let l = (h.spec.lcx, h.spec.lcy);
            if self.parts.iter().any(|p| p.alight() && p.lot() == Some(l)) {
                n += 1;
                this = this || h.is(lot);
            }
        }
        (n, this)
    }

    // The warmth that `q`, in full flames, gives `p` each second. `wind`: its strength, as a vector; `rain`: 0 to 1.
    pub fn gives(&self, q: &Part, p: &Part, wind: [f64; 2], rain: f64) -> f64 {
        let (dx, dy) = (p.at[0] - q.at[0], p.at[1] - q.at[1]);
        let far = (dx * dx + dy * dy).sqrt();
        let (ex, ey) = if far > 1.0e-6 { (dx / far, dy / far) } else { (0.0, 0.0) };
        let along = wind[0] * ex + wind[1] * ey;
        let takes = blaze::takes(p.stuff());
        if let (What::Room { lot_x: x0, lot_y: y0, floor: k0, i: i0, j: j0 }, What::Room { lot_x: x1, lot_y: y1, floor: k1, i: i1, j: j1 }) = (q.what, p.what) {
            if x0 == x1 && y0 == y1 {
                let beside = (i0 as i32 - i1 as i32).abs() + (j0 as i32 - j1 as i32).abs();
                let up = k1 as i32 - k0 as i32;
                return if beside > 1 || up.abs() > 1 || (beside == 0 && up == 0) { 0.0 } else { blaze::within(up, beside == 1, along) };
            }
        }
        let gap = far - q.edge(ex, ey) - p.edge(ex, ey);
        let mut gives = if gap <= TOUCHES {
            let up = if p.at[2] > q.at[2] + q.high - 10.0 { 1 } else if q.at[2] > p.at[2] + p.high - 10.0 { -1 } else { 0 };
            blaze::within(up, false, along)
        } else {
            blaze::across(gap, along, p.at[2] + p.high < q.at[2] + 10.0)
        };
        if gives <= 0.0 {
            return 0.0;
        }
        // through the walls of a house, from what is outside it
        let mut under_roof = false;
        for (room, other) in [(q, p), (p, q)] {
            if let What::Room { lot_x, lot_y, i, j, .. } = room.what {
                if let Some(h) = self.house((lot_x, lot_y)) {
                    if housechange::over(&h.spec, other.at[0], other.at[1], 4.0) && other.at[2] < h.spec.top() {
                        under_roof = true;
                    } else if !h.outer(i, j) {
                        return 0.0;
                    } else if !h.wooden {
                        gives *= blaze::SHELL;
                    }
                }
            }
        }
        gives * takes * if under_roof { 1.0 } else { blaze::dry(rain) }
    }
}

impl HouseWalk {
    // The pieces of its walls that can burn and still stand: each with what it is made of. A window is one of them.
    pub fn wall_pieces(&self) -> Vec<(crate::housewalk::Cut, u8)> {
        let mut out = Vec::new();
        self.each_piece(&mut out);
        out.retain(|(c, stuff)| blaze::lasts(*stuff, 1.0) > 0.0 && !self.window_gone(c));
        out
    }
}

// The open house of this lot: its slot, and which there.
pub(crate) fn home_of(world: &World, lot: (f64, f64)) -> Option<(usize, usize)> {
    for i in 0..world.slots.len() {
        if world.slots[i].live {
            for k in 0..world.slots[i].open.len() {
                let s = &world.slots[i].open[k].spec;
                if s.lcx == lot.0 && s.lcy == lot.1 {
                    return Some((i, k));
                }
            }
        }
    }
    None
}

impl Survival {
    // What burns within r of a place, in plan, as cold parts; a house with all of its own, if any of it is within r.
    fn burnable(&mut self, world: &World, x: f64, y: f64, r: f64, out: &mut Vec<Part>) {
        out.clear();
        let mut near: Vec<Obstacle> = std::mem::replace(&mut self.scratch, Vec::new());
        world.obstacles_near(x, y, r + CROWN, &mut near); // (a trunk is a trunk there, whatever its crown)
        for o in near.iter() {
            if o.house || o.kind == KIND_CAR || o.kind == KIND_BLOCK || o.kind == KIND_LOG || o.kind == KIND_CAMP {
                continue;
            }
            let (stuff, size) = match breakwall::stuff_of(o) {
                Some(s) => s,
                None => continue,
            };
            let lasts = blaze::lasts(stuff, size);
            if lasts <= 0.0 {
                continue;
            }
            // (a tree is as wide as its crown and what lies dry under it)
            let wide = o.crown_r.max(o.hu) + LITTER;
            let half = if stuff == breaking::TREE { (wide, wide) } else { (o.hu, o.hv.max(1.0)) };
            let foot = if stuff == breaking::TREE { world.footing(o.x, o.y) } else { o.z0 };
            let p = Part::new(What::Thing { kind: o.kind, stuff: stuff, size: size }, [o.x, o.y, foot], (o.ux, o.uy), half, o.top.max(o.crown_top) - foot, lasts);
            if p.off(x, y) <= r {
                out.push(p);
            }
        }
        self.scratch = near;
        // houses with rooms
        if world.houses {
            for i in 0..world.slots.len() {
                if !world.slots[i].live {
                    continue;
                }
                for h in world.slots[i].open.iter() {
                    let (dx, dy) = (h.cx - x, h.cy - y);
                    if dx * dx + dy * dy > (h.reach + r) * (h.reach + r) || breakwall::outer_stuff(&h.spec).is_none() || !housechange::over(&h.spec, x, y, r) {
                        continue;
                    }
                    let house = House::new(h);
                    let first = out.len();
                    house.parts(h, out);
                    // (what has burnt there before does not burn again)
                    for p in out[first..].iter_mut() {
                        if let What::Room { floor, i, j, .. } = p.what {
                            if world.doors.is_burnt(h.spec.lcx, h.spec.lcy, floor, i, j) && !world.doors.is_doused(h.spec.lcx, h.spec.lcy, floor, i, j) {
                                p.age = p.lasts;
                                p.spent = true;
                            }
                        }
                    }
                }
            }
        }
        // felled trees
        for l in world.logs.list.iter() {
            let (dx, dy) = (l.x - x, l.y - y);
            if dx * dx + dy * dy > (l.high + r) * (l.high + r) || !l.lies() || l.burnt || l.post != 0 {
                continue;
            }
            for k in 0..l.n {
                if !l.has(k) {
                    continue;
                }
                let (h0, h1) = l.ends(k);
                let (p, q) = (l.point(h0), l.point(h1));
                let at = [(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5, p[2].min(q[2]) - l.thick(h0)];
                let (ax, ay) = (q[0] - p[0], q[1] - p[1]);
                let long = (ax * ax + ay * ay).sqrt().max(1.0e-6);
                let what = What::Length { x: l.x, y: l.y, part: l.part, k: k };
                let wide = if h1 > l.crown { l.crown_r * 0.6 } else { l.thick(h0) };
                let part = Part::new(what, at, (ax / long, ay / long), (long * 0.5, wide), (p[2] - q[2]).abs() + 2.0 * l.thick(h0), blaze::LOG);
                if part.off(x, y) <= r {
                    out.push(part);
                }
            }
        }
        // what the player built and crafted
        for b in world.blocks.list.iter() {
            let lasts = blaze::lasts(building::def(b.kind).stuff, 1.0);
            let half = building::SIDE * 0.5;
            let p = Part::new(What::Block { kind: b.kind }, [b.x, b.y, b.z], (b.ux, b.uy), (half, b.half()), b.top() - b.z, 35.0);
            if lasts > 0.0 && p.off(x, y) <= r {
                out.push(p);
            }
        }
        for c in self.craft.props.iter() {
            let p = Part::new(What::Prop { id: c.id }, [c.x, c.y, c.z], (1.0, 0.0), (14.0, 14.0), 26.0, 35.0);
            if c.kind != craft::PROP_CAMPFIRE && blaze::lasts(camp::stuff(c.kind).0, 1.0) > 0.0 && p.off(x, y) <= r {
                out.push(p);
            }
        }
        for f in world.doors.forts.iter() {
            let wide = (f.cut.hi - f.cut.lo) * 0.5;
            let p = Part::new(What::Board { id: f.id }, [f.x, f.y, f.z], (1.0, 0.0), (wide, wide), f.cut.z1 - f.cut.z0, 35.0);
            if f.stage > 0 && f.kind != structure::PLATE && p.off(x, y) <= r {
                out.push(p);
            }
        }
    }

    // A house whose parts are in the list is in the list of houses.
    fn knows(&mut self, world: &World, p: &Part) {
        if let Some(lot) = p.lot() {
            if self.blaze.house(lot).is_none() {
                if let Some((i, k)) = home_of(world, lot) {
                    self.blaze.houses.push(House::new(&world.slots[i].open[k]));
                }
            }
        }
    }

    // What burns within `wide` of a place gets `share` of the warmth that sets it alight, at once; what is behind a wall of brick or plaster hardly any
    // of it. For everything that is hot and no part itself: burning petrol, a campfire, an explosion.
    pub fn warm(&mut self, world: &World, at: [f64; 3], wide: f64, share: f64) {
        self.warm_by(world, at, wide, share, false);
    }

    // The same. `small`: by a campfire or a zombie, which a tree gets nothing from through its crown: only at its trunk.
    fn warm_by(&mut self, world: &World, at: [f64; 3], wide: f64, share: f64, small: bool) {
        if !self.mode.spreads {
            return;
        }
        let mut near = std::mem::replace(&mut self.blaze.near, Vec::new());
        self.burnable(world, at[0], at[1], wide, &mut near);
        for p in near.iter() {
            self.knows(world, p);
        }
        for p in near.iter() {
            let off = match p.what {
                What::Thing { stuff: breaking::TREE, .. } if small => ((at[0] - p.at[0]) * (at[0] - p.at[0]) + (at[1] - p.at[1]) * (at[1] - p.at[1])).sqrt() - 10.0,
                _ => p.off(at[0], at[1]),
            };
            let within = off <= wide && p.at_height(at[2]);
            let house = p.lot().and_then(|l| self.blaze.house(l)).copied();
            let shell = match house {
                Some(h) if !h.wooden && !housechange::over(&h.spec, at[0], at[1], 0.0) => blaze::SHELL,
                _ => 1.0,
            };
            if !within && house.is_none() {
                continue;
            }
            let n = self.blaze.place_of(p);
            if within && self.blaze.parts[n].age < 0.0 {
                self.blaze.parts[n].heat += share * shell * blaze::takes(p.stuff());
                self.blaze.parts[n].from = p.nearest(at[0], at[1]);
            }
        }
        self.blaze.near = near;
    }

    // A step of all that burns: after everything that may set something alight, before the houses are asked whether they stand (collapse_ask).
    pub fn blaze_step(&mut self, s: &Step, world: &mut World) {
        if !self.mode.spreads {
            return;
        }
        if !self.fires.burning.is_empty() {
            self.blaze.pools -= s.dt;
            if self.blaze.pools <= 0.0 {
                self.blaze.pools = POOLS;
                for k in 0..self.fires.burning.len() {
                    let f = self.fires.burning[k];
                    self.warm(world, [f.x, f.y, f.z], crate::survive_fire::WIDE * 0.9, POOLS / blaze::POOL * f.strength());
                }
            }
        }
        self.blaze.clock += s.dt;
        while self.blaze.trees.first().map_or(false, |t| *t < self.blaze.clock - 3600.0) {
            let _ = self.blaze.trees.remove(0);
        }
        self.blaze_hot(s, world);
        self.blaze_others();
        if !self.blaze.any() {
            return;
        }
        self.blaze_houses(world);
        let (wind, rain) = self.blaze.held.unwrap_or(([self.wind[0] / WIND_FULL, self.wind[1] / WIND_FULL], self.rain));
        for p in self.blaze.parts.iter_mut() {
            if p.age >= 0.0 {
                p.age += s.dt;
            }
            if p.wet > 0.0 {
                p.wet = (p.wet - s.dt).max(0.0);
            }
        }
        self.blaze_rain(world, rain);
        self.blaze_looks(world, wind, rain);
        self.blaze_warms(s.dt, wind, rain);
        self.blaze_sparks(world, s.dt, wind, rain);
        self.blaze_catches(world, rain);
        self.blaze_falls(world, s.dt);
        world.begin_edits();
        self.blaze_ends(world);
        self.blaze_trees(world, s.dt);
        world.flush_edits();
        self.blaze_walls(world, s.dt);
        self.blaze_smoke(world, s.dt);
        self.blaze_forgets();
    }

    // What is hot of itself and no part: campfires, zombies that burn, cars that burn. And what burns beside a car or a gas bottle harms it.
    fn blaze_hot(&mut self, s: &Step, world: &World) {
        self.blaze.tick = self.blaze.tick.wrapping_add(1);
        let tick = self.blaze.tick;
        let beat = BEAT as f64 * s.dt;
        if tick % BEAT == 0 {
            for k in 0..self.craft.props.len() {
                let p = self.craft.props[k];
                if p.kind == craft::PROP_CAMPFIRE && p.on {
                    self.warm_by(world, [p.x, p.y, p.z + 5.0], blaze::CAMP_REACH, beat * blaze::CAMP_GIVES, true);
                }
            }
            if let Some(c) = s.cars {
                for car in c.harmed(self.player.x, self.player.y, LEFT).iter() {
                    if car.dead >= 0.0 && car.dead < crash::BURNS {
                        self.warm(world, [car.x, car.y, car.z + 20.0], blaze::CAR_REACH, beat * blaze::CAR_GIVES);
                    }
                }
            }
        }
        // (each zombie in its own step)
        for i in 0..self.foes.list.len() {
            let z = self.foes.list[i];
            if (tick.wrapping_add(i as u32)) % BEAT == 0 && z.alive() && z.burn > 0.0 {
                self.warm_by(world, [z.x + z.face_x * 20.0, z.y + z.face_y * 20.0, z.z + 30.0], 20.0, beat * blaze::ZOMBIE_GIVES, true);
            }
        }
        if tick % SECOND == 0 && self.blaze.parts.iter().any(|p| p.alight()) {
            self.blaze_cars(world);
            self.blaze_sets_off(world);
        }
    }

    // What the others make of it: the dead hear a house that burns and come to see; people who are not the player take what burns for walls on their ways.
    fn blaze_others(&mut self) {
        if self.blaze.tick % SECOND == 0 {
            self.npcs.ways.hot.clear();
            if self.npcs.on {
                for p in self.blaze.parts.iter().filter(|p| p.alight()) {
                    let mut o = Obstacle::new(KIND_CAMP);
                    (o.x, o.y, o.ux, o.uy, o.hu, o.hv) = (p.at[0], p.at[1], p.u.0, p.u.1, p.half.0, p.half.1);
                    (o.z0, o.top) = (p.at[2], p.at[2] + p.high);
                    self.npcs.ways.hot.push(o);
                }
            }
        }
        if self.blaze.tick % (blaze::ROARS * SECOND as f64) as u32 == 0 {
            for k in 0..self.blaze.houses.len() {
                let h = self.blaze.houses[k];
                let n = self.blaze.alight_in((h.spec.lcx, h.spec.lcy));
                if n > 0 {
                    let share = n as f64 / (h.along as f64 * h.deep as f64 * h.storeys as f64);
                    let (x, y) = to_world(&h.spec, h.spec.shift, h.spec.front_b - h.spec.d * 0.5);
                    self.foes.noise(x, y, h.spec.base, blaze::ROAR * (0.3 + 2.1 * share).min(1.0));
                }
            }
        }
    }

    // A car beside what burns high loses its condition (game.rs hands this to Cars with what blasts have done to them).
    fn blaze_cars(&mut self, world: &World) {
        let mut found: Vec<(f64, f64)> = Vec::new();
        let mut near: Vec<Obstacle> = std::mem::replace(&mut self.scratch, Vec::new());
        for p in self.blaze.parts.iter() {
            if !p.alight() || p.vigour() < 0.5 {
                continue;
            }
            world.obstacles_near(p.at[0], p.at[1], p.half.0.max(p.half.1) + 140.0, &mut near);
            for o in near.iter() {
                if o.kind != KIND_CAR || !p.at_height(o.z0 + 20.0) || found.contains(&(o.x, o.y)) {
                    continue;
                }
                // (the point of the car nearest to the part)
                let q = p.nearest(o.x, o.y);
                let (dx, dy) = (q.0 - o.x, q.1 - o.y);
                let u = (dx * o.ux + dy * o.uy).max(-o.hu).min(o.hu);
                let v = (dy * o.ux - dx * o.uy).max(-o.hv).min(o.hv);
                if p.off(o.x + u * o.ux - v * o.uy, o.y + u * o.uy + v * o.ux) <= 40.0 {
                    found.push((o.x, o.y));
                }
            }
        }
        self.scratch = near;
        for (x, y) in found {
            self.blasts.cars.push((x, y, blaze::CAR_LOSES, 0));
        }
    }

    // The houses fill with smoke, and it goes again; who stands up in it loses health.
    fn blaze_smoke(&mut self, world: &World, dt: f64) {
        self.blaze.airs -= dt;
        let looks = self.blaze.airs <= 0.0;
        if looks {
            self.blaze.airs = AFRESH;
        }
        for k in 0..self.blaze.houses.len() {
            let lot = (self.blaze.houses[k].spec.lcx, self.blaze.houses[k].spec.lcy);
            let mut n = 0;
            let mut low = u8::MAX;
            let mut low_z = 0.0;
            for p in self.blaze.parts.iter() {
                if let (What::Room { lot_x, lot_y, floor, .. }, true) = (p.what, p.alight()) {
                    if (lot_x, lot_y) == lot {
                        n += 1;
                        if floor < low {
                            low = floor;
                            low_z = p.at[2];
                        }
                    }
                }
            }
            if looks {
                self.blaze.houses[k].airy = airy(world, &self.blaze.houses[k].spec);
            }
            let h = &mut self.blaze.houses[k];
            h.smoke = blaze::smokes(h.smoke, if h.airy { 0 } else { n }, dt);
            if n > 0 {
                h.low = low;
                h.low_z = low_z;
            }
        }
        self.blaze_chokes(dt);
    }

    // Smoke takes so much each second from who stands upright in it; who sneaks or lies is under it. Zombies do not mind it.
    fn blaze_chokes(&mut self, dt: f64) {
        let p = self.player;
        let low = p.sneaking || self.lying || p.low > 0.5;
        let mine = if self.dead || low || !p.on_foot { None } else { self.blaze.smoke_at(p.x, p.y, p.z) };
        match mine {
            Some(k) => {
                if !self.blaze.houses[k].told {
                    self.blaze.houses[k].told = true;
                    self.fort_say("smoke: get down");
                }
                self.blaze.choke += dt;
                if self.blaze.choke >= 1.0 {
                    self.blaze.choke -= 1.0;
                    self.hurt_player_by(Blow::Fire, blaze::SMOKE, [p.x, p.y, p.z], false);
                }
            }
            None => self.blaze.choke = 0.0,
        }
        self.blaze.others += dt;
        if self.blaze.others < 1.0 {
            return;
        }
        self.blaze.others -= 1.0;
        let mut choking: Vec<(u32, [f64; 3])> = Vec::new();
        for n in self.npcs.list.iter() {
            let q = n.place();
            if !n.dead && !n.aloft() && n.crouch <= 0.5 && self.blaze.smoke_at(q[0], q[1], q[2]).is_some() {
                choking.push((n.id, q));
            }
        }
        for (id, q) in choking {
            self.npc_wounded(id, blaze::SMOKE, false, 0, q);
        }
    }

    // A house that is not open any more, because it has come down or the player has left it, is not in the list any more. One that has come down is black by so much as it had burnt, and goes on burning in
    // heaps if it did then. One that the player has left so far behind that it shuts: of wood with more than half of it alight or burnt it is rubble at
    // once, else its fire goes out and what had burnt stays black. (One house comes down like that in a step: its chunk is made again for it.)
    fn blaze_houses(&mut self, world: &mut World) {
        let mut k = 0;
        let mut razed = false;
        while k < self.blaze.houses.len() {
            let house = self.blaze.houses[k];
            let lot = (house.spec.lcx, house.spec.lcy);
            if home_of(world, lot).is_some() {
                k += 1;
                continue;
            }
            let (mut burnt, mut alight) = (0, false);
            for p in self.blaze.parts.iter().filter(|p| p.lot() == Some(lot)) {
                burnt += if p.age >= 0.0 { 1 } else { 0 };
                alight = alight || p.alight();
            }
            let all = house.along as f64 * house.deep as f64 * house.storeys as f64;
            let share = (burnt as f64 / all).min(1.0);
            let of_lot = |r: &Ruin| r.spec.lcx == lot.0 && r.spec.lcy == lot.1;
            if let Some(r) = world.ruins.list.iter().position(of_lot) {
                let ruin = &mut world.ruins.list[r];
                ruin.burnt = ruin.burnt.max(share);
                if alight {
                    self.blaze_heaps(ruin);
                }
            } else if house.wooden && share > 0.5 {
                if razed {
                    k += 1;
                    continue;
                }
                razed = true;
                world.raze_again(&[lot].to_vec(), (self.player.x, self.player.y));
                match world.ruins.list.iter_mut().find(|r| of_lot(r)) {
                    Some(ruin) => ruin.burnt = ruin.burnt.max(share),
                    None => self.stays_black(world, lot),
                }
            } else {
                self.stays_black(world, lot);
            }
            self.blaze.parts.retain(|p| p.lot() != Some(lot));
            let _ = self.blaze.houses.remove(k);
        }
    }

    // What has burnt of a house that goes from the list is black for good.
    fn stays_black(&mut self, world: &mut World, lot: (f64, f64)) {
        for p in self.blaze.parts.iter() {
            if let What::Room { floor, i, j, .. } = p.what {
                if p.lot() == Some(lot) && p.age >= 0.0 && !p.spent {
                    let _ = world.doors.burns(lot.0, lot.1, floor, i, j);
                }
            }
        }
    }

    // What burns of a house that has come down: heaps over its footprint, two deep.
    fn blaze_heaps(&mut self, r: &Ruin) {
        let s = r.spec;
        let n = ((s.w * s.d / (blaze::HEAP * blaze::HEAP)).round() as usize).max(blaze::HEAPS.0).min(blaze::HEAPS.1);
        let along = (n + 1) / 2;
        let (w, d) = (s.w / along as f64, s.d * 0.5);
        for j in 0..2 {
            for i in 0..along {
                let (x, y) = to_world(&s, s.shift - s.w * 0.5 + (i as f64 + 0.5) * w, s.front_b - s.d + (j as f64 + 0.5) * d);
                let lasts = blaze::SMOULDERS.0 + (blaze::SMOULDERS.1 - blaze::SMOULDERS.0) * mixed(x, y, 5430);
                let what = What::Heap { lot_x: s.lcx, lot_y: s.lcy, k: (j * along + i) as u8 };
                let mut p = Part::new(what, [x, y, s.base], (-s.fy, s.fx), (w * 0.5, d * 0.5), r.high + blaze::HEAP_OVER, lasts);
                (p.heat, p.age) = (1.0, 0.0);
                self.blaze.parts.push(p);
            }
        }
    }

    // Those that burn look for what is about them, a few in each step.
    fn blaze_looks(&mut self, world: &World, wind: [f64; 2], rain: f64) {
        let strong = (wind[0] * wind[0] + wind[1] * wind[1]).sqrt();
        let r = blaze::reach(strong);
        let mut looked = 0;
        for n in 0..self.blaze.parts.len() {
            let q = self.blaze.parts[n];
            if looked >= LOOKS {
                break;
            }
            if !q.alight() || q.age - q.asked < AGAIN {
                continue;
            }
            self.blaze.parts[n].asked = q.age;
            looked += 1;
            let mut near = std::mem::replace(&mut self.blaze.near, Vec::new());
            self.burnable(world, q.at[0], q.at[1], r + q.half.0.max(q.half.1), &mut near);
            for p in near.iter() {
                self.knows(world, p);
            }
            for p in near.iter() {
                // (a house that gets any warmth is there with all its parts: they light each other)
                if p.lot().is_some() || self.blaze.gives(&q, p, wind, rain) > 0.0 {
                    self.blaze.place_of(p);
                }
            }
            self.blaze.near = near;
        }
    }

    // Those that do not burn yet get warm from all that do, a tenth of them in each step.
    fn blaze_warms(&mut self, dt: f64, wind: [f64; 2], rain: f64) {
        self.blaze.turn = (self.blaze.turn + 1) % TURNS;
        let mut hot: Vec<(Part, f64)> = Vec::new();
        for q in self.blaze.parts.iter() {
            if q.alight() {
                hot.push((*q, q.vigour()));
            }
        }
        let strong = (wind[0] * wind[0] + wind[1] * wind[1]).sqrt();
        let r = blaze::reach(strong);
        let mut n = self.blaze.turn;
        while n < self.blaze.parts.len() {
            let p = self.blaze.parts[n];
            if p.age < 0.0 {
                let mut gets = 0.0;
                let mut most = (0.0, p.from); // of one of them, and the place it reaches first
                for (q, high) in hot.iter() {
                    let (dx, dy) = (p.at[0] - q.at[0], p.at[1] - q.at[1]);
                    let far = r + p.half.0 + p.half.1 + q.half.0 + q.half.1;
                    if dx * dx + dy * dy < far * far {
                        let one = self.blaze.gives(q, &p, wind, rain) * high;
                        gets += one;
                        if one > most.0 {
                            most = (one, p.nearest(q.at[0], q.at[1]));
                        }
                    }
                }
                self.blaze.parts[n].heat = blaze::warms(p.heat, gets, dt * TURNS as f64);
                self.blaze.parts[n].from = most.1;
            }
            n += TURNS;
        }
    }

    // A strong wind carries sparks: what they come down on catches, in the open and on the roofs of wooden houses.
    fn blaze_sparks(&mut self, world: &World, dt: f64, wind: [f64; 2], rain: f64) {
        let strong = (wind[0] * wind[0] + wind[1] * wind[1]).sqrt();
        if strong < blaze::SPARKS_FROM {
            return;
        }
        for n in 0..self.blaze.parts.len() {
            let q = self.blaze.parts[n];
            // (each part draws once a second of its age)
            let second = q.age.floor();
            if !q.alight() || (q.age - dt).floor() == second {
                continue;
            }
            let k = second as i32 * 4;
            let draw = |i: i32| mixed(q.at[0], q.at[1] + q.at[2], 5410 + k + i);
            if !blaze::sparks(q.vigour(), strong, rain, draw(0)) {
                continue;
            }
            let turn = ((draw(1) * 2.0 - 1.0) * blaze::SPARKS_ASIDE) as f32;
            let (s, c) = (fang::math::sin(turn) as f64, fang::math::cos(turn) as f64);
            let far = (blaze::SPARKS_FAR.0 + (blaze::SPARKS_FAR.1 - blaze::SPARKS_FAR.0) * draw(2)) / strong;
            let (x, y) = (q.at[0] + (wind[0] * c - wind[1] * s) * far, q.at[1] + (wind[1] * c + wind[0] * s) * far);
            let mut near = std::mem::replace(&mut self.blaze.near, Vec::new());
            self.burnable(world, x, y, 0.0, &mut near);
            for p in near.iter() {
                self.knows(world, p);
            }
            for p in near.iter() {
                let at = self.blaze.place_of(p);
                let lands = match p.what {
                    What::Room { floor, .. } => p.off(x, y) <= 0.0 && p.lot().and_then(|l| self.blaze.house(l)).map_or(false, |h| h.wooden && floor + 1 == h.storeys),
                    _ => true,
                };
                if lands && self.blaze.parts[at].age < 0.0 {
                    self.blaze.parts[at].heat += 1.0;
                    self.blaze.parts[at].from = p.nearest(x, y);
                }
            }
            self.blaze.near = near;
        }
    }

    fn blaze_catches(&mut self, world: &World, rain: f64) {
        let mut alight = self.blaze.alight();
        let mut trees = self.blaze.trees_alight();
        for n in 0..self.blaze.parts.len() {
            let p = self.blaze.parts[n];
            if p.age >= 0.0 || p.heat < 1.0 {
                continue;
            }
            // what is wet does not catch, nor any more tree after so many in an hour
            if p.wet > 0.0 || (rain >= blaze::DOUSES && self.in_the_open(world, &p)) || (p.is_tree() && self.blaze.trees.len() >= blaze::TREES_AN_HOUR) {
                self.blaze.parts[n].heat = 0.0;
                continue;
            }
            // what is over the bounds waits
            let waits = alight >= blaze::MOST || (p.is_tree() && trees >= blaze::TREES_AT_ONCE) || match p.lot() {
                Some(l) => {
                    let (houses, this) = self.blaze.houses_alight(l);
                    !this && houses >= blaze::HOUSES
                }
                None => matches!(p.what, What::Thing { .. }) && world.changes_left() < blaze::SPARE,
            };
            if waits {
                self.blaze.parts[n].heat = 1.0;
                continue;
            }
            self.blaze.parts[n].age = 0.0;
            alight += 1;
            if p.is_tree() {
                trees += 1;
                self.blaze.trees.push(self.blaze.clock);
            }
            self.event(EventKind::Catches, p.at[0], p.at[1], p.at[2] + p.high * 0.5, p.stuff() as f64);
        }
    }

    // A piece of a house of one's own that comes down takes its fire along: that does not hang where the piece was, but burns out on the ground.
    fn blaze_falls(&mut self, world: &World, dt: f64) {
        self.blaze.parts.retain(|p| !matches!(p.what, What::Block { .. }) || p.alight() || world.blocks.stands_at(p.at));
        for p in self.blaze.parts.iter_mut() {
            if !matches!(p.what, What::Block { .. }) || p.age >= p.lasts || world.blocks.stands_at(p.at) {
                continue;
            }
            p.lasts = p.lasts.min(p.age + EMBERS);
            p.high = p.high.min(EMBERS_HIGH);
            p.at[2] = (p.at[2] - FALLS * dt).max(world.footing(p.at[0], p.at[1])).min(p.at[2]);
        }
    }

    // What has burnt for its time is used up. (A part of a house stays in the list, burnt out, until all of the house has.)
    fn blaze_ends(&mut self, world: &mut World) {
        let mut things: Vec<(Obstacle, u8, f64)> = Vec::new();
        let mut ended = 0;
        let mut n = 0;
        while n < self.blaze.parts.len() && ended < ENDS {
            let p = self.blaze.parts[n];
            if p.age < p.lasts || p.age < 0.0 || p.lot().is_some() || p.is_tree() {
                n += 1;
                continue;
            }
            ended += 1;
            let _ = self.blaze.parts.remove(n);
            match p.what {
                What::Thing { kind, stuff, size } => {
                    world.obstacles_near(p.at[0], p.at[1], 1.0, &mut self.scratch);
                    if let Some(o) = self.scratch.iter().find(|o| o.kind == kind && o.x == p.at[0] && o.y == p.at[1]) {
                        things.push((*o, stuff, size));
                    }
                }
                What::Length { x, y, part, k } => {
                    if let Some(i) = world.logs.list.iter().position(|l| l.x == x && l.y == y && l.part == part) {
                        if world.logs.list[i].has(k) {
                            world.logs.list[i].gone |= 1 << k;
                            world.logs.touch();
                        }
                    }
                }
                What::Block { .. } => {
                    if let Some(i) = world.blocks.list.iter().position(|b| b.x == p.at[0] && b.y == p.at[1] && b.z == p.at[2]) {
                        let _ = self.harm(world, Harmed::Block(i), 1.0, By::Fire);
                    }
                }
                What::Board { id } => {
                    if let Some(i) = world.doors.forts.iter().position(|f| f.id == id) {
                        let _ = self.harm(world, Harmed::Fort(i), 1.0, By::Fire);
                    }
                }
                What::Prop { id } => self.camp_burns(world, id),
                What::Room { .. } | What::Heap { .. } => {}
            }
        }
        if !things.is_empty() {
            let turn = (mixed(things[0].0.x, things[0].0.y, 5401) * 6.283) as f32;
            let _ = self.harm(world, Harmed::Things(things, (fang::math::cos(turn) as f64, fang::math::sin(turn) as f64)), 1.0, By::Fire);
        }
    }

    // Trees that burn out within a second of one another go in one change of the world, each falling some way of its own.
    fn blaze_trees(&mut self, world: &mut World, dt: f64) {
        let ended = |p: &Part| p.is_tree() && p.age >= p.lasts && p.age >= 0.0;
        if !self.blaze.parts.iter().any(ended) {
            return;
        }
        if self.blaze.felling <= 0.0 {
            self.blaze.felling = blaze::TOGETHER;
        }
        self.blaze.felling -= dt;
        if self.blaze.felling > 0.0 {
            return;
        }
        let mut trees: Vec<(Obstacle, (f64, f64))> = Vec::new();
        for p in self.blaze.parts.iter().filter(|p| ended(p)) {
            world.obstacles_near(p.at[0], p.at[1], 1.0, &mut self.scratch);
            if let Some(o) = self.scratch.iter().find(|o| o.kind == KIND_TRUNK && o.x == p.at[0] && o.y == p.at[1]) {
                let turn = (mixed(o.x, o.y, 5401) * 6.283) as f32;
                trees.push((*o, (fang::math::cos(turn) as f64, fang::math::sin(turn) as f64)));
            }
        }
        self.blaze.parts.retain(|p| !ended(p));
        if !trees.is_empty() && world.fell_burnt(&trees, (self.player.x, self.player.y), blaze::BLACK_LIE) {
            self.breaking.broken += trees.len() as u32;
        }
    }

    // Rain puts out what burns under the open sky, each after its own seconds of it: what is left stands, a house's part black, and may catch again when it is
    // dry. Looked at once a second.
    fn blaze_rain(&mut self, world: &mut World, rain: f64) {
        if rain < blaze::DOUSES || self.blaze.tick % SECOND != 0 {
            return;
        }
        let mut n = 0;
        while n < self.blaze.parts.len() {
            let p = self.blaze.parts[n];
            if !p.alight() || !self.in_the_open(world, &p) {
                n += 1;
                continue;
            }
            self.blaze.parts[n].rained += 1.0;
            if p.rained + 1.0 < blaze::DOUSED.0 + (blaze::DOUSED.1 - blaze::DOUSED.0) * mixed(p.at[0], p.at[1], 5431) {
                n += 1;
                continue;
            }
            self.put_out(world, n, true);
            // (rubble that is out is rubble, and nothing more)
            if let What::Heap { .. } = p.what {
                let _ = self.blaze.parts.remove(n);
            } else {
                n += 1;
            }
        }
    }

    // Is this part under the open sky? A part of a house only where the roof over it is open; all else unless a whole roof is over it.
    fn in_the_open(&self, world: &World, p: &Part) -> bool {
        match p.what {
            What::Room { floor, .. } => p.lot().and_then(|l| self.blaze.house(l)).map_or(false, |h| floor + 1 == h.storeys && world.doors.roof_hole(&h.spec, p.at[0], p.at[1]).is_some()),
            What::Heap { .. } => true,
            _ => !world.slots.iter().filter(|s| s.live).any(|s| s.open.iter().any(|h| housechange::over(&h.spec, p.at[0], p.at[1], 0.0) && p.at[2] < h.spec.top() && world.doors.roof_hole(&h.spec, p.at[0], p.at[1]).is_none())),
        }
    }

    // Water on what burns: after what else E does in the step. It is offered for the next one only while E would do nothing else. `able`: on foot with the
    // hands free.
    pub(crate) fn blaze_douse(&mut self, s: &Step, world: &mut World, able: bool) {
        if let Some(p) = self.blaze.douse.take() {
            if able && s.keys.interact && self.use_prompt().is_none() {
                if let (Some(n), Some((cell, left))) = (self.blaze.parts.iter().position(|q| q.is(&p) && q.alight()), self.water_held()) {
                    self.bag.turn_into(cell, left);
                    if let What::Room { lot_x, lot_y, floor, i, j } = p.what {
                        world.doors.wets(lot_x, lot_y, floor, i, j);
                    }
                    self.put_out(world, n, false);
                    self.blaze.parts[n].wet = blaze::WET;
                    // (rubble that is out is rubble, and nothing more)
                    if let What::Heap { .. } = p.what {
                        let _ = self.blaze.parts.remove(n);
                    }
                }
            }
        }
        let free = able && !self.ui_open() && !self.building.on && self.leap_at.is_none() && self.blaze.any();
        self.blaze.douse = if free && self.water_held().is_some() && self.use_prompt().is_none() { self.to_douse(world) } else { None };
    }

    // Water that is carried: where it is, and what is left of it once a filling is gone. What is in the hand first.
    fn water_held(&self) -> Option<(Cell, ItemId)> {
        let mut found = None;
        for what in [item::HALF_CANTEEN, item::WATER, item::CANTEEN] {
            if let (Some(cell), Some(left)) = (self.bag.find(what), item::leaves(what)) {
                if cell.place == HANDS {
                    return Some((cell, left));
                }
                if found.is_none() {
                    found = Some((cell, left));
                }
            }
        }
        found
    }

    // The nearest part that burns within reach and in sight of who stands there.
    fn to_douse(&mut self, world: &World) -> Option<Part> {
        let (x, y, z) = (self.player.x, self.player.y, self.player.z);
        let mut best: Option<(f64, Part)> = None;
        let mut near = std::mem::replace(&mut self.scratch, Vec::new());
        for p in self.blaze.parts.iter() {
            if !p.alight() || !p.at_height(z) {
                continue;
            }
            // (a tree burns in its crown: what is thrown goes on its trunk)
            let (far, to) = if p.is_tree() {
                let (dx, dy) = (x - p.at[0], y - p.at[1]);
                (((dx * dx + dy * dy).sqrt() - 10.0).max(0.0), (p.at[0], p.at[1]))
            } else if p.flames(x, y, blaze::WATER_REACH) {
                (p.off(x, y), p.nearest(x, y))
            } else {
                continue;
            };
            if far > blaze::WATER_REACH || best.map_or(false, |b| b.0 <= far) {
                continue;
            }
            // (to a little short of it, so that it is not in the way itself)
            let (dx, dy) = (x - to.0, y - to.1);
            let d = (dx * dx + dy * dy).sqrt();
            let short = if d > 8.0 { 8.0 / d } else { 1.0 };
            let at = [to.0 + dx * short, to.1 + dy * short, (z + 40.0).max(p.at[2] + 5.0).min(p.at[2] + p.high - 5.0)];
            if world.sight_blocked([x, y, z + 45.0], at, &mut near).is_none() {
                best = Some((far, *p));
            }
        }
        self.scratch = near;
        best.map(|b| b.1)
    }

    // Part n of the list is out, as if it had never burnt: but what it has lost is lost. `black`: and a part of a house stays black (rain).
    fn put_out(&mut self, world: &mut World, n: usize, black: bool) {
        let p = self.blaze.parts[n];
        if let What::Room { lot_x, lot_y, floor, i, j } = p.what {
            if black && world.doors.douses(lot_x, lot_y, floor, i, j) {
                if let Some((slot, _)) = home_of(world, (lot_x, lot_y)) {
                    world.slots[slot].stale = true;
                }
            }
        }
        let q = &mut self.blaze.parts[n];
        (q.heat, q.age, q.rained, q.asked, q.from) = (0.0, -1.0, 0.0, -2.0 * AGAIN, (q.at[0], q.at[1]));
        self.event(EventKind::Hisses, p.at[0], p.at[1], p.at[2] + p.high * 0.5, 0.0);
    }

    // What a house loses to the fire goes together, so that its chunk is made again once for all of it: what has burnt through of its walls, the furniture
    // and doors in its parts, its roof over them. At most every two seconds for one house, and never for two houses in one step.
    fn blaze_walls(&mut self, world: &mut World, dt: f64) {
        let mut taken = false;
        for k in 0..self.blaze.houses.len() {
            self.blaze.houses[k].walls -= dt;
            if taken || self.blaze.houses[k].walls > 0.0 {
                continue;
            }
            self.blaze.houses[k].walls = WALLS;
            let house = self.blaze.houses[k];
            let lot = (house.spec.lcx, house.spec.lcy);
            let mut ages: Vec<(u8, u8, u8, f64)> = Vec::new(); // of its parts that burn or have burnt
            let mut tops: Vec<Part> = Vec::new(); // of those of the top storey whose roof is to open
            let mut alight = false;
            for p in self.blaze.parts.iter() {
                if let What::Room { lot_x, lot_y, floor, i, j } = p.what {
                    if (lot_x, lot_y) == lot && p.age >= 0.0 && !p.spent {
                        ages.push((floor, i, j, p.age));
                        alight = alight || p.alight();
                        if floor + 1 == house.storeys && p.age >= blaze::ROOF {
                            tops.push(*p);
                        }
                    }
                }
            }
            let (slot, at) = match home_of(world, lot) {
                Some(h) => h,
                None => continue,
            };
            self.blaze.houses[k].swept = !alight;
            if ages.is_empty() {
                continue;
            }
            let age_of = |floor: usize, cell: (u8, u8)| ages.iter().find(|p| p.0 as usize == floor && (p.1, p.2) == cell).map(|p| p.3);
            let h = &world.slots[slot].open[at];
            let mut gone: Vec<WallHit> = Vec::new();
            for (cut, stuff) in h.wall_pieces().iter() {
                let (u, v) = ((cut.lo + cut.hi) * 0.5, (cut.t0 + cut.t1) * 0.5);
                let (a, f) = if cut.along_i { (u, v) } else { (v, u) };
                let age = match age_of(cut.floor, house.cell(h, a, f)) {
                    Some(age) => age,
                    None => continue,
                };
                let ends = if *stuff == breaking::WINDOW { GLASS } else { blaze::HOUSE * blaze::through(mixed(house.spec.lcx + a, house.spec.lcy + f, (cut.z0 - house.spec.base) as i32)) };
                if age >= ends {
                    gone.push(WallHit { t: 0.0, slot: slot, house: at, cut: *cut, stuff: *stuff });
                }
            }
            let mut pieces: Vec<PieceHit> = Vec::new();
            if let Some(plan) = housewalk::find_plan(&world.plans, &house.spec).filter(|n| world.plans[*n].ready()) {
                for (n, p) in world.plans[plan].pieces.iter().enumerate() {
                    let burns = wreck::made_of(p.kind).map_or(false, |m| blaze::lasts(m.1, 1.0) > 0.0);
                    if p.state == furnish::REMOVED || p.floor >= h.storeys || !burns {
                        continue;
                    }
                    let goes = blaze::FURNITURE.0 + (blaze::FURNITURE.1 - blaze::FURNITURE.0) * mixed(house.spec.lcx + p.x, house.spec.lcy + p.y, 5420 + p.floor as i32);
                    if age_of(p.floor, house.cell(h, h.a0 + p.x, h.f0 + p.y)).map_or(false, |age| age >= goes) {
                        pieces.push(PieceHit { t: 0.0, slot: slot, house: at, plan: plan, n: n, piece: *p });
                    }
                }
            }
            let mut doors: Vec<DoorAt> = Vec::new();
            for n in 0..h.doors.len() {
                let d = DoorAt { slot: slot, house: at, n: n };
                if h.doors[n].hp <= 0.0 || !world.door_breaks(d) {
                    continue;
                }
                let (x, y, _z) = world.door_place(d);
                let (a, f) = to_local(&house.spec, x, y);
                if age_of(h.cuts[h.doors[n].cut].floor, house.cell(h, a, f)).map_or(false, |age| age >= blaze::DOOR) {
                    doors.push(d);
                }
            }
            taken = gone.len() > 0 || pieces.len() > 0 || doors.len() > 0;
            for m in gone.iter() {
                let _ = self.harm(world, Harmed::Wall(*m, (0.0, 0.0)), 1.0, By::Fire);
            }
            for m in pieces.iter() {
                let _ = self.harm(world, Harmed::Piece(*m, (0.0, 0.0)), 1.0, By::Fire);
            }
            for d in doors.iter() {
                let _ = self.harm(world, Harmed::Door(*d, (0.0, 0.0)), 1.0, By::Fire);
            }
            taken = self.blaze_roof(world, k, &tops) || taken;
            for (floor, i, j, age) in ages.iter() {
                if *age >= blaze::SOOT && world.doors.burns(lot.0, lot.1, *floor, *i, *j) {
                    world.slots[slot].stale = true;
                    taken = true;
                }
            }
        }
    }

    // The roof opens over the parts of the top storey that have burnt long enough: a hole half as long and as wide as the part.
    fn blaze_roof(&mut self, world: &mut World, k: usize, tops: &Vec<Part>) -> bool {
        let house = self.blaze.houses[k];
        if !house.wooden && !house.spec.pitched {
            return false;
        }
        let mut opened = false;
        for p in tops.iter() {
            if self.blaze.houses[k].roofed >= blaze::ROOFS {
                break;
            }
            if world.doors.roof_hole(&house.spec, p.at[0], p.at[1]).is_some() {
                continue;
            }
            // (a hole has its long side first)
            let (long, wide, way) = if p.half.0 >= p.half.1 { (p.half.0, p.half.1, p.u) } else { (p.half.1, p.half.0, (-p.u.1, p.u.0)) };
            if world.open_roof(&house.spec, RoofHole::new(&house.spec, p.at[0], p.at[1], way.0, way.1, long * 0.5, wide * 0.5)) {
                self.blaze.houses[k].roofed += 1;
                self.logs_come_down(world, &house.spec);
                opened = true;
            }
        }
        opened
    }

    // What lay in or on a piece of furniture that burns is gone, but for a third of it, which falls to the floor.
    pub(crate) fn spill_burnt(&mut self, spec: &HouseSpec, pieces: &Vec<Piece>, n: usize, floor: f64) {
        let before = self.loot.ground.len();
        self.spill(spec, pieces, n, floor);
        let mut k = before;
        while k < self.loot.ground.len() {
            let g = &self.loot.ground[k];
            if mixed(g.x + g.stack.item as f64, g.y, 5421) < blaze::LEFT_OF_IT {
                k += 1;
            } else {
                let _ = self.loot.ground.remove(k);
            }
        }
    }

    // What is cold again, or far from the player, goes from the list; a house's parts all together, when none burns and none is warm.
    fn blaze_forgets(&mut self) {
        let mut k = 0;
        while k < self.blaze.houses.len() {
            let lot = (self.blaze.houses[k].spec.lcx, self.blaze.houses[k].spec.lcy);
            // (and one that has burnt stays until it has lost what it was to)
            let house = self.blaze.houses[k];
            let owes = !house.swept && self.blaze.parts.iter().any(|p| p.lot() == Some(lot) && p.age >= 0.0 && !p.spent);
            if owes || self.blaze.parts.iter().any(|p| p.lot() == Some(lot) && (p.alight() || p.wet > 0.0 || (p.age < 0.0 && p.heat > 0.0))) {
                k += 1;
                continue;
            }
            self.blaze.parts.retain(|p| p.lot() != Some(lot));
            let _ = self.blaze.houses.remove(k);
        }
        let (x, y) = (self.player.x, self.player.y);
        let burns = self.blaze.parts.iter().any(|p| p.alight());
        self.blaze.parts.retain(|p| p.lot().is_some() || (((p.at[0] - x).abs() < LEFT && (p.at[1] - y).abs() < LEFT) && (p.heat > 0.0 || p.age >= 0.0 || p.wet > 0.0 || burns)));
    }

    // For the console: "burn X Y [wide W]".
    pub fn burn_word(&mut self, world: &World, arg: &str, eye: [f64; 3], dir: [f64; 3]) -> String {
        if !self.mode.spreads {
            return "nothing spreads in this mode".to_string();
        }
        let mut at: Vec<f64> = Vec::new();
        let mut wide = 20.0;
        let mut words = arg.split_whitespace();
        while let Some(w) = words.next() {
            let v = if w == "wide" { words.next().and_then(|n| n.parse::<f64>().ok()) } else { w.parse::<f64>().ok() };
            match (w, v) {
                ("wide", Some(v)) => wide = v,
                (_, Some(v)) => at.push(v),
                _ => return "burn X Y wide W".to_string(),
            }
        }
        let p = if at.len() == 2 {
            [at[0], at[1], world.footing(at[0], at[1]) + 40.0]
        } else {
            let to = [eye[0] + dir[0] * 3000.0, eye[1] + dir[1] * 3000.0, eye[2] + dir[2] * 3000.0];
            let k = world.sight_blocked(eye, to, &mut self.scratch).unwrap_or(1.0);
            [eye[0] + (to[0] - eye[0]) * k, eye[1] + (to[1] - eye[1]) * k, eye[2] + (to[2] - eye[2]) * k]
        };
        // (all at its height, whatever it is made of)
        self.warm(world, p, wide, 10.0);
        let n = self.blaze.parts.iter().filter(|q| q.age < 0.0 && q.heat >= 1.0).count();
        if n == 0 { "nothing there burns".to_string() } else { format!("{} catch fire", n) }
    }
}

// Does smoke get out of this house: is so much of its outer walls or of its roof open?
fn airy(world: &World, spec: &HouseSpec) -> bool {
    if world.doors.roofs.iter().filter(|h| h.is_of(spec)).count() >= HOLES {
        return true;
    }
    let (i, k) = match home_of(world, (spec.lcx, spec.lcy)) {
        Some(h) => h,
        None => return false,
    };
    let held = world.slots[i].open[k].held(&world.doors);
    let (mut whole, mut all) = (0, 0);
    for side in held.iter() {
        whole += side.0 as u32;
        all += side.1 as u32;
    }
    all > 0 && (whole as f64) <= HOLDS * all as f64
}

// Is who stands with the feet at (x, y, z) in water, deep enough to put out what burns on them?
pub(crate) fn wades(world: &World, x: f64, y: f64, z: f64) -> bool {
    let deep = world.water_over(x, y);
    deep > WADES && z < world.footing(x, y) + deep - WADES
}

// Is this place of the plan in the part of a house at (i, j)? (For who draws or asks.)
pub fn in_cell(h: &HouseWalk, house: &House, x: f64, y: f64) -> Option<(u8, u8)> {
    let (a, f) = to_local(&h.spec, x, y);
    if a < h.a0 || a > h.a1 || f < h.f0 || f > h.f1 { None } else { Some(house.cell(h, a, f)) }
}
