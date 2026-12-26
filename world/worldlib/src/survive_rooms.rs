// survive_rooms - a way round the furniture. The zombies' ways through a house (survive_foes.rs: a graph of its doorways and wall ends) take
// no notice of what stands in the rooms, and step round one piece at a time; a counter or a table with its chairs across a room holds
// them there for good. For one that is held up so, and for one that has come in through a window (survive_sill.rs), the storey is laid
// out in small squares, and the way is searched through those that are free. Shut doors count as open: they get beaten down.

use crate::housewalk::{Flight, HouseWalk, HEAD};

const CELL: f64 = 8.0; // game units
const MOST: usize = 16000; // cells: bigger storeys are done without
const HELD: f64 = 1.0; // seconds a search is good for: furniture breaks, doors swing
const KEPT: usize = 12; // searches kept
const ROOM: f64 = 10.5; // a body's radius here: a little less than the widest one, which slides along what it touches
const FAR: u16 = 0xFFFF;
const AHEAD: usize = 9; // the way is cut short over so many squares, if they are free
const NEAR: i32 = 2; // one that touches something stands in a square that is not free: so far off the next is looked for,
const NEAR_GOAL: i32 = 5; // and so far from where it wants to get to

// The steps to one goal from everywhere on a storey.
struct Field {
    lot_x: f64,
    lot_y: f64,
    floor: usize,
    goal: (i32, i32),
    made: f64,
    a0: f64,
    f0: f64,
    w: i32,
    h: i32,
    steps: Vec<u16>,
}

pub struct Rooms {
    fields: Vec<Field>,
    pub now: f64, // the age of the zombies' world
}

fn cell_in(f: &Field, a: f64, b: f64) -> (i32, i32) {
    (((a - f.a0) / CELL).floor() as i32, ((b - f.f0) / CELL).floor() as i32)
}

impl Field {
    fn at(&self, c: (i32, i32)) -> u16 {
        if c.0 < 0 || c.1 < 0 || c.0 >= self.w || c.1 >= self.h {
            return FAR;
        }
        self.steps[(c.1 * self.w + c.0) as usize]
    }

    // The square one starts from who stands at (a, b): his own, or the one next to it that is nearest to the goal.
    fn from(&self, a: f64, b: f64) -> Option<(i32, i32)> {
        let c = cell_in(self, a, b);
        if self.at(c) != FAR {
            return Some(c);
        }
        for r in 1..(NEAR + 1) {
            let mut best = FAR;
            let mut found = None;
            for dy in -r..(r + 1) {
                for dx in -r..(r + 1) {
                    let n = (c.0 + dx, c.1 + dy);
                    if self.at(n) < best {
                        best = self.at(n);
                        found = Some(n);
                    }
                }
            }
            if found.is_some() {
                return found;
            }
        }
        None
    }

    // Are all squares between the middles of two free?
    fn free_line(&self, p: (i32, i32), q: (i32, i32)) -> bool {
        let n = (q.0 - p.0).abs().max((q.1 - p.1).abs()) * 2;
        for k in 0..(n + 1) {
            let t = (k as f64) / (n.max(1) as f64);
            let x = (p.0 as f64) + 0.5 + ((q.0 - p.0) as f64) * t;
            let y = (p.1 as f64) + 0.5 + ((q.1 - p.1) as f64) * t;
            if self.at((x.floor() as i32, y.floor() as i32)) == FAR {
                return false;
            }
        }
        true
    }
}

fn build(h: &HouseWalk, floor: usize, goal: (f64, f64), now: f64) -> Option<Field> {
    let (a0, a1, f0, f1) = h.foot(floor);
    let w = ((a1 - a0) / CELL).ceil().max(1.0) as i32;
    let n = ((f1 - f0) / CELL).ceil().max(1.0) as i32;
    if (w as usize) * (n as usize) > MOST {
        return None;
    }
    let mut f = Field { lot_x: h.spec.lcx, lot_y: h.spec.lcy, floor: floor, goal: (0, 0), made: now, a0: a0, f0: f0, w: w, h: n, steps: vec![0; (w as usize) * (n as usize)] };
    f.goal = cell_in(&f, goal.0, goal.1);
    let z = h.floor_z(floor);
    // what stands there; `steps` is 0 where one can be and FAR where not, until the search has filled it
    let fill = |f: &mut Field, a0: f64, a1: f64, f0: f64, f1: f64| {
        let x0 = (((a0 - ROOM - f.a0) / CELL - 0.5).ceil() as i32).max(0);
        let x1 = (((a1 + ROOM - f.a0) / CELL - 0.5).floor() as i32).min(f.w - 1);
        let y0 = (((f0 - ROOM - f.f0) / CELL - 0.5).ceil() as i32).max(0);
        let y1 = (((f1 + ROOM - f.f0) / CELL - 0.5).floor() as i32).min(f.h - 1);
        for y in y0..(y1 + 1) {
            for x in x0..(x1 + 1) {
                f.steps[(y * f.w + x) as usize] = FAR;
            }
        }
    };
    for b in h.solid.iter().chain(h.pieces.iter()) {
        if z + HEAD > b.z0 && z < b.z1 - 1.0 {
            fill(&mut f, b.a0, b.a1, b.f0, b.f1);
        }
    }
    for s in h.stairs.iter() {
        if s.floor == floor || s.floor + 1 == floor {
            fill(&mut f, s.b.a0 + ROOM, s.b.a1 - ROOM, s.b.f0 + ROOM, s.b.f1 - ROOM);
        }
        if s.floor == floor {
            for b in s.sides(ROOM * 0.6) {
                fill(&mut f, b.a0, b.a1, b.f0, b.f1);
            }
        }
    }
    for r in h.rails.iter() {
        if r.floor == floor {
            fill(&mut f, r.b.a0, r.b.a1, r.b.f0, r.b.f1);
        }
    }
    // where the goal's own square is not free, the nearest that is
    let mut first = None;
    let mut near = 1.0e12;
    for dy in -NEAR_GOAL..(NEAR_GOAL + 1) {
        for dx in -NEAR_GOAL..(NEAR_GOAL + 1) {
            let c = (f.goal.0 + dx, f.goal.1 + dy);
            let x = f.a0 + ((c.0 as f64) + 0.5) * CELL - goal.0;
            let y = f.f0 + ((c.1 as f64) + 0.5) * CELL - goal.1;
            if f.at(c) == 0 && x * x + y * y < near {
                near = x * x + y * y;
                first = Some(c);
            }
        }
    }
    let mut list: Vec<(i32, i32)> = Vec::new();
    if let Some(c) = first {
        f.steps[(c.1 * w + c.0) as usize] = 1;
        list.push(c);
    }
    let mut k = 0;
    while k < list.len() {
        let c = list[k];
        k += 1;
        let d = f.at(c) + 1;
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let n = (c.0 + dx, c.1 + dy);
            // (not between two corners)
            if f.at(n) == 0 && f.at((c.0 + dx, c.1)) != FAR && f.at((c.0, c.1 + dy)) != FAR {
                f.steps[(n.1 * w + n.0) as usize] = d;
                list.push(n);
            }
        }
    }
    for s in f.steps.iter_mut() {
        if *s == 0 {
            *s = FAR;
        }
    }
    Some(f)
}

impl Rooms {
    pub fn new() -> Rooms {
        Rooms { fields: Vec::new(), now: 0.0 }
    }

    pub fn clear(&mut self) {
        self.fields.clear();
    }

    // The search for this goal, made if there is none or it is old. None: the storey is too big.
    fn field(&mut self, h: &HouseWalk, floor: usize, goal: (f64, f64)) -> Option<usize> {
        let mut old = 0;
        for i in 0..self.fields.len() {
            let f = &self.fields[i];
            if f.lot_x == h.spec.lcx && f.lot_y == h.spec.lcy && f.floor == floor && f.goal == cell_in(f, goal.0, goal.1) {
                if self.now - f.made < HELD && self.now >= f.made {
                    return Some(i);
                }
                self.fields[i] = build(h, floor, goal, self.now)?;
                return Some(i);
            }
            if f.made < self.fields[old].made {
                old = i;
            }
        }
        let f = build(h, floor, goal, self.now)?;
        if self.fields.len() < KEPT {
            self.fields.push(f);
            return Some(self.fields.len() - 1);
        }
        self.fields[old] = f;
        Some(old)
    }

    // Does a way lead from p to q on one storey, both in the house's frame? (Where nothing was searched: as far as one knows.)
    pub fn joined(&mut self, h: &HouseWalk, floor: usize, p: (f64, f64), q: (f64, f64)) -> bool {
        match self.field(h, floor, q) {
            Some(i) => self.fields[i].from(p.0, p.1).is_some(),
            None => true,
        }
    }

    // The next point on the way from p to q; None if there is none, or one is as good as there.
    pub fn next(&mut self, h: &HouseWalk, floor: usize, p: (f64, f64), q: (f64, f64)) -> Option<(f64, f64)> {
        let i = self.field(h, floor, q)?;
        let f = &self.fields[i];
        let start = f.from(p.0, p.1)?;
        let mut at = start;
        let mut go = start;
        for _k in 0..AHEAD {
            let mut best = f.at(at);
            let mut n = at;
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let c = (at.0 + dx, at.1 + dy);
                if f.at(c) < best && f.at((at.0 + dx, at.1)) != FAR && f.at((at.0, at.1 + dy)) != FAR {
                    best = f.at(c);
                    n = c;
                }
            }
            if n == at {
                break;
            }
            at = n;
            if f.free_line(start, at) {
                go = at;
            }
        }
        if go == start && f.at(start) <= 1 {
            return None;
        }
        Some((f.a0 + ((go.0 as f64) + 0.5) * CELL, f.f0 + ((go.1 as f64) + 0.5) * CELL))
    }
}

// Is (a, b), feet at z, on a flight between two floors?
pub fn on_stairs(h: &HouseWalk, a: f64, b: f64, z: f64) -> bool {
    h.stairs.iter().any(|s: &Flight| s.carries(a, b, z))
}
