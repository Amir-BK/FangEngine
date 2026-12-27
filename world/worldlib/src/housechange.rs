// housechange - which houses a change of the edit file's lines touched (World::change_edits while playing). A house is named by its place
// (lcx, lcy), and what is kept under the name is of the house as it was: its plan and door records (world.rs), its searches and who lives
// in it (survive_edits.rs). It is another house when anything it is built from differs, except the level of its ground, which a
// neighbour's bank can move.

use worldgen::edits::{self, chunk_of, Edits, Place};
use worldgen::terrain::Ctx;

use crate::things;
use crate::town::{self, HouseSpec};
use crate::world::World;

struct Looked {
    cx: i32,
    cy: i32,
    gone: Vec<HouseSpec>, // were there and are not
    come: Vec<HouseSpec>, // are there and were not
}

pub struct HouseChange {
    was: Edits,              // the edits as they were
    regions: Vec<[f64; 4]>,  // no house named outside these rectangles changed
    looked: Vec<Looked>,     // the chunks asked about so far
}

// One house, but for the level of its ground.
pub fn same(a: &HouseSpec, b: &HouseSpec) -> bool {
    a.civic == b.civic && a.lcx == b.lcx && a.lcy == b.lcy && a.fx == b.fx && a.fy == b.fy && a.w == b.w && a.d == b.d && a.front_b == b.front_b && a.shift == b.shift && a.storeys == b.storeys && a.wi == b.wi && a.ri == b.ri && a.pitched == b.pitched && a.ridge_lat == b.ridge_lat && a.door_side == b.door_side
}

// Those of `a` that `b` has no equal of.
fn without(a: &Vec<HouseSpec>, b: &Vec<HouseSpec>) -> Vec<HouseSpec> {
    let mut out = Vec::new();
    for i in 0..a.len() {
        if !b.iter().any(|s| same(s, &a[i])) {
            out.push(a[i]);
        }
    }
    out
}

// Does the house's footprint, grown by `margin`, hold (x, y)?
pub fn over(s: &HouseSpec, x: f64, y: f64, margin: f64) -> bool {
    let (dx, dy) = (x - s.lcx, y - s.lcy);
    let a = dy * s.fx - dx * s.fy - s.shift;
    let f = dx * s.fx + dy * s.fy - (s.front_b - s.d * 0.5);
    a.abs() <= s.w * 0.5 + margin && f.abs() <= s.d * 0.5 + margin
}

// The nearest point outside the footprint grown by `margin`, for one that it holds.
pub fn beside(s: &HouseSpec, x: f64, y: f64, margin: f64) -> (f64, f64) {
    let (dx, dy) = (x - s.lcx, y - s.lcy);
    let mid = s.front_b - s.d * 0.5;
    let mut a = dy * s.fx - dx * s.fy - s.shift;
    let mut f = dx * s.fx + dy * s.fy - mid;
    let (ha, hf) = (s.w * 0.5 + margin + 1.0, s.d * 0.5 + margin + 1.0);
    if ha - a.abs() < hf - f.abs() {
        a = if a < 0.0 { -ha } else { ha };
    } else {
        f = if f < 0.0 { -hf } else { hf };
    }
    let (a, f) = (a + s.shift, f + mid);
    (s.lcx - s.fy * a + s.fx * f, s.lcy + s.fx * a + s.fy * f)
}

// One line of a house as the same house.
pub(crate) fn same_line(a: &Place, b: &Place) -> bool {
    a.kind == b.kind && a.variant == b.variant && a.x == b.x && a.y == b.y && a.turn == b.turn && a.storeys == b.storeys && a.walls == b.walls && a.roof == b.roof && a.shape == b.shape && a.door == b.door
}

// The houses that a change of the edits raises: those of lines that were not there, and the seed's that a removal gives back. Asked
// before the change is made, for whoever stands where one of them will.
pub struct Raised {
    was: Edits,
    now: Edits,
}

const REACH: f64 = 600.0; // no house's footprint is farther than this from its middle

impl Raised {
    pub fn new(was: Edits, now: Edits) -> Raised {
        Raised { was: was, now: now }
    }

    // A raised house whose footprint, grown by `margin`, holds (x, y).
    pub fn over(&self, world: &mut World, x: f64, y: f64, margin: f64) -> Option<HouseSpec> {
        for p in self.now.places.iter() {
            if p.kind != edits::HOUSE || self.was.places.iter().any(|q| same_line(p, q)) {
                continue;
            }
            // (the level of its ground does not matter to where it stands)
            let s = town::placed_spec(p, 0.0);
            if over(&s, x, y, margin) {
                return Some(s);
            }
        }
        let back = self.was.removals.iter().any(|r| {
            let (dx, dy) = (x - r.x, y - r.y);
            let far = r.r + REACH + margin;
            r.kind == edits::HOUSE && !self.now.removals.iter().any(|q| q.kind == r.kind && q.x == r.x && q.y == r.y && q.r == r.r) && dx * dx + dy * dy <= far * far
        });
        if !back {
            return None;
        }
        let mut kept = self.now.clone();
        std::mem::swap(&mut world.cache.edits, &mut kept);
        let list = things::house_specs_near(world, x, y, REACH + margin);
        std::mem::swap(&mut world.cache.edits, &mut kept);
        for k in 0..list.len() {
            let s = list[k].0;
            if over(&s, x, y, margin) && town::house_gone(&self.was, &s) {
                return Some(s);
            }
        }
        None
    }
}

impl HouseChange {
    pub fn new(was: Edits, regions: Vec<[f64; 4]>) -> HouseChange {
        HouseChange { was: was, regions: regions, looked: Vec::new() }
    }

    fn touches(&self, rect: [f64; 4]) -> bool {
        for r in self.regions.iter() {
            if r[0] <= rect[2] && r[2] >= rect[0] && r[1] <= rect[3] && r[3] >= rect[1] {
                return true;
            }
        }
        false
    }

    // The houses named in chunk (cx, cy) as the world's edits have them.
    fn list(world: &mut World, cx: i32, cy: i32) -> Vec<HouseSpec> {
        let ctx = Ctx::new(&world.seed, &mut world.cache, cx, cy);
        let mut listed = Vec::new();
        town::houses(&ctx, cx, cy, 0.0, &mut listed);
        let mut out = Vec::new();
        for i in 0..listed.len() {
            out.push(listed[i].0);
        }
        out
    }

    fn look(&mut self, world: &mut World, cx: i32, cy: i32) -> usize {
        for i in 0..self.looked.len() {
            if self.looked[i].cx == cx && self.looked[i].cy == cy {
                return i;
            }
        }
        let now = HouseChange::list(world, cx, cy);
        std::mem::swap(&mut world.cache.edits, &mut self.was);
        let then = HouseChange::list(world, cx, cy);
        std::mem::swap(&mut world.cache.edits, &mut self.was);
        self.looked.push(Looked { cx: cx, cy: cy, gone: without(&then, &now), come: without(&now, &then) });
        self.looked.len() - 1
    }

    // Is the house named (x, y) another one than it was, or gone, or new? (To the unit, as searches keep a name.) A house of a crooked town is listed
    // where its middle is, which may be in a chunk beside that of its name.
    pub fn renamed(&mut self, world: &mut World, x: f64, y: f64) -> bool {
        if !self.touches([x, y, x, y]) {
            return false;
        }
        let at = |s: &HouseSpec| s.lcx.floor() == x.floor() && s.lcy.floor() == y.floor();
        for (dx, dy) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
            let (cx, cy) = (chunk_of(x) + dx, chunk_of(y) + dy);
            let (x0, y0) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
            if !self.touches([x0, y0, x0 + 1000.0, y0 + 1000.0]) {
                continue;
            }
            let i = self.look(world, cx, cy);
            if self.looked[i].gone.iter().any(|s| at(s)) || self.looked[i].come.iter().any(|s| at(s)) {
                return true;
            }
        }
        false
    }

    // A changed house whose footprint, grown by `margin`, holds (x, y): one that was there (`new` false) or one that is (true). A house
    // is named within two chunks of everything of it.
    pub fn over(&mut self, world: &mut World, x: f64, y: f64, margin: f64, new: bool) -> Option<HouseSpec> {
        let (px, py) = (chunk_of(x), chunk_of(y));
        for cy in (py - 2)..(py + 3) {
            for cx in (px - 2)..(px + 3) {
                let (x0, y0) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
                if !self.touches([x0, y0, x0 + 1000.0, y0 + 1000.0]) {
                    continue;
                }
                let i = self.look(world, cx, cy);
                let list = if new { &self.looked[i].come } else { &self.looked[i].gone };
                for k in 0..list.len() {
                    if over(&list[k], x, y, margin) {
                        return Some(list[k]);
                    }
                }
            }
        }
        None
    }
}
