// survive_crash - what comes of a car that runs into something in survival for one (rules: survival::crash): what its front meets in this
// step, what gives way to it and what is only worn, what then stands in its way inside a house with holes, and afterwards the pieces that
// fly, the noise and what lies about. The car breaks walls itself (cars.rs, in its own step) and leaves a list, which survival carries on
// with in the same frame: everything else is broken there, the way whatever else breaks things does it (survive_harm.rs).

use fang::math::{cos, sin};
use survival::breaking;
use survival::camp;
use survival::crash;
use survival::needs::End;
use survival::structure;

use crate::breakwall::WallHit;
use crate::cardrive::{world_point, CarState, Floor, Rooms, HALF_LENGTH};
use crate::carmodel::roof_top;
use crate::cars::Cars;
use crate::collide::sight_enter;
use crate::doors::DoorAt;
use crate::game::Game;
use crate::housewalk::{to_local, to_world, Block, HouseWalk};
use crate::obstacle::{Obstacle, KIND_BOX};
use crate::survive::{EventKind, Survival};
use crate::survive_harm::{By, Harmed};
use crate::world::World;
use crate::wreck::{made_of, PieceHit};

const ACROSS: [f64; 5] = [-47.0, -23.0, 0.0, 23.0, 47.0]; // where the rays leave the front: no column of 40 slips between two of them
const ROW: f64 = 33.0; // as tall as a row of a wall's pieces about is (breakwall.rs)
const THIN: f64 = 12.0; // a wall this thin across the car's way has a ray of its own
const INSET: f64 = 3.0; // the rays begin this far behind the front,
const AHEAD: f64 = 4.0; // and look so far beyond where the front comes in this step
const SPREAD: f64 = 94.0; // at a slant, how much farther the other corner is from a wall than the first, at most
const RIDES: f64 = 16.0; // a car rides over what is lower than this above a floor (the sills under the holes among it)
const SCRAPES: f64 = 3.0; // and what hangs so little below its roof does not hold it
const BESIDE: f64 = 200.0; // houses this far beyond their reach are looked at
const ALL: f64 = 1000.0; // of its strength taken off what gives way: all of it

// What a car's front can meet.
#[derive(Clone, Copy)]
pub enum Target {
    Wall(WallHit),
    Door(DoorAt),
    Fort(usize),
    Block(usize),
    Piece(PieceHit),
    Crafted(u32),
}

// What a car did to a thing, for survival to carry on with.
#[derive(Clone, Copy)]
pub struct Knock {
    pub what: Target,
    pub part: f64,        // of its full strength, taken off
    pub left: f64,        // of a wall, which the car has taken it off itself: what is left
    pub way: (f64, f64), // the way the car went
    pub at: [f64; 3],     // where it met it
}

// A thing the front meets: what it takes to get through, and how much of the car's speed goes into it.
#[derive(Clone, Copy)]
struct Met {
    what: Target,
    full: Option<f64>, // whole, in rounds (None: it holds anything)
    left: f64,         // of that
    across: f64,       // the part of the speed that goes into it, 0 to 1
    t: f64,            // how far along the ray
    at: [f64; 3],
}

// What comes of a step of a car.
pub enum Burst {
    Clear,                 // nothing in the way that a car does anything to
    Through(f64),          // all of it gave way: the car goes on at this speed, from where it is
    Holds(Vec<Knock>),     // it does not: what wears, if the car in fact runs into it
}

fn same_target(a: &Target, b: &Target) -> bool {
    match (a, b) {
        (Target::Wall(p), Target::Wall(q)) => {
            let (c, d) = (&p.cut, &q.cut);
            p.slot == q.slot && p.house == q.house && c.floor == d.floor && c.along_i == d.along_i && (c.lo - d.lo).abs() < 0.02 && (c.hi - d.hi).abs() < 0.02 && (c.z0 - d.z0).abs() < 0.02 && (c.t0 - d.t0).abs() < 0.02
        }
        (Target::Door(p), Target::Door(q)) => p.slot == q.slot && p.house == q.house && p.n == q.n,
        (Target::Fort(p), Target::Fort(q)) => p == q,
        (Target::Block(p), Target::Block(q)) => p == q,
        (Target::Piece(p), Target::Piece(q)) => p.slot == q.slot && p.house == q.house && p.plan == q.plan && p.n == q.n,
        (Target::Crafted(p), Target::Crafted(q)) => p == q,
        _ => false,
    }
}

// The open houses that can matter to a car at (x, y).
fn near_houses(world: &World, x: f64, y: f64) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for i in 0..world.slots.len() {
        if !world.slots[i].live {
            continue;
        }
        for k in 0..world.slots[i].open.len() {
            let h = &world.slots[i].open[k];
            if (h.cx - x).abs() <= h.reach + BESIDE && (h.cy - y).abs() <= h.reach + BESIDE {
                out.push((i, k));
            }
        }
    }
    out
}

// The part of a heading that goes into a wall that runs along the house's `a` (or across it).
fn across(h: &HouseWalk, along_i: bool, c: f64, s: f64) -> f64 {
    let (nx, ny) = if along_i { (h.spec.fx, h.spec.fy) } else { (-h.spec.fy, h.spec.fx) };
    (c * nx + s * ny).abs()
}

// What each ray from the front (or, backwards, from the tail) meets first, of every kind of thing, within `reach` of it.
fn met(world: &World, car: &CarState, level: f64, rows: usize, reach: f64, crafted: &[(u32, u8, f64)]) -> Vec<Met> {
    let end = if car.speed < 0.0 { -1.0 } else { 1.0 };
    let (c, s) = (cos(car.angle as f32) as f64, sin(car.angle as f32) as f64);
    let mut out: Vec<Met> = Vec::new();
    let add = |m: Met, out: &mut Vec<Met>| {
        match out.iter().position(|o| same_target(&o.what, &m.what)) {
            Some(n) => {
                if m.t < out[n].t {
                    out[n] = m;
                }
            }
            None => out.push(m),
        }
    };
    // and one at each thin wall that runs the car's way, which would slip between them
    let mut across_at: Vec<f64> = ACROSS.to_vec();
    let front = world_point(car, end * HALF_LENGTH, 0.0);
    let side = {
        let o = world_point(car, 0.0, 1.0);
        (o.0 - car.x, o.1 - car.y)
    };
    for (i, k) in near_houses(world, front.0, front.1) {
        let h = &world.slots[i].open[k];
        for w in h.walls.iter().filter(|w| w.floor == 0) {
            let (p, q) = (to_world(&h.spec, w.b.a0, w.b.f0), to_world(&h.spec, w.b.a1, w.b.f1));
            let lateral = |o: (f64, f64)| (o.0 - car.x) * side.0 + (o.1 - car.y) * side.1;
            let ahead = |o: (f64, f64)| ((o.0 - car.x) * c + (o.1 - car.y) * s) * end;
            let (l0, l1) = (lateral(p), lateral(q));
            let (a0, a1) = (ahead(p).min(ahead(q)), ahead(p).max(ahead(q)));
            let mid = (l0 + l1) * 0.5;
            if (l1 - l0).abs() < THIN && mid.abs() <= ACROSS[ACROSS.len() - 1] && a1 > HALF_LENGTH - INSET && a0 < HALF_LENGTH + reach {
                across_at.push(mid);
            }
        }
    }
    for k in 0..across_at.len() {
        for row in 0..rows {
            let z = level + ROW * 0.5 + ROW * (row as f64) - 2.0;
            let from = world_point(car, end * (HALF_LENGTH - INSET), across_at[k]);
            let to = world_point(car, end * (HALF_LENGTH + reach), across_at[k]);
            let p = [from.0, from.1, z];
            let q = [to.0, to.1, z];
            let d = [q[0] - p[0], q[1] - p[1], 0.0];
            let here = |t: f64| [p[0] + d[0] * t, p[1] + d[1] * t, z];
            if let Some(w) = world.wall_met(p, q, true) {
                if !world.wall_gone(&w) {
                    let h = &world.slots[w.slot].open[w.house];
                    let spec = h.spec;
                    let left = world.doors.holes.iter().find(|o| o.lot_x == spec.lcx && o.lot_y == spec.lcy && same_cut(&o.cut, &w.cut)).map_or(1.0, |o| o.left);
                    // a ray that comes in between a wall's two faces has met its end: then what goes along the wall goes into it (one that starts in the wall is a corner that touches it)
                    let at = here(w.t);
                    let (a, f) = to_local(&spec, at[0], at[1]);
                    let thick = if w.cut.along_i { f } else { a };
                    let side = across(h, w.cut.along_i, c, s);
                    let into = if w.t > 1.0e-6 && thick > w.cut.t0 + 0.1 && thick < w.cut.t1 - 0.1 { (1.0 - side * side).max(0.0).sqrt() } else { side };
                    add(Met { what: Target::Wall(w), full: crash::strength(w.stuff), left: left, across: into, t: w.t, at: at }, &mut out);
                }
            }
            if let Some((t, door)) = world.door_met(p, q) {
                let h = &world.slots[door.slot].open[door.house];
                let cut = h.cuts[h.doors[door.n].cut];
                let holds = world.door_holds(door).0 / world.doors.full.max(1.0e-6);
                let full = if world.door_breaks(door) { crash::strength(breaking::DOOR) } else { None };
                add(Met { what: Target::Door(door), full: full, left: holds, across: across(h, cut.along_i, c, s), t: t, at: here(t) }, &mut out);
            }
            if let Some((t, n)) = world.fort_met(p, q) {
                let f = world.doors.forts[n];
                let (stuff, _size) = structure::face(f.kind, f.stage);
                let full = crash::strength(if stuff == breaking::PLATE { breaking::PLATE } else { breaking::PLANKS });
                let nx = across_fort(world, n, c, s);
                add(Met { what: Target::Fort(n), full: full, left: (f.hp / f.whole.max(1.0e-6)).min(1.0), across: nx, t: t, at: here(t) }, &mut out);
            }
            if let Some(m) = world.furniture_met(p, q) {
                if let Some((_named, stuff, _size)) = made_of(m.piece.kind) {
                    let (lx, ly) = (world.plans[m.plan].x, world.plans[m.plan].y);
                    let piece = m.piece;
                    let left = world.doors.wrecks.iter().find(|w| w.lot_x == lx && w.lot_y == ly && w.kind == piece.kind && w.floor == piece.floor && (w.x - piece.x).abs() < 0.01 && (w.y - piece.y).abs() < 0.01).map_or(1.0, |w| w.left);
                    add(Met { what: Target::Piece(m), full: crash::strength(stuff), left: left, across: 1.0, t: m.t, at: here(m.t) }, &mut out);
                }
            }
            if world.blocks.any() {
                let (t, n) = world.blocks.enter(p, q, 0.0);
                if t <= 1.0 {
                    let b = world.blocks.list[n];
                    let stuff = survival::building::def(b.kind).stuff;
                    add(Met { what: Target::Block(n), full: crash::strength(stuff), left: b.left, across: 1.0, t: t, at: here(t) }, &mut out);
                }
            }
            for n in 0..world.blocks.camp.len() {
                let (id, o) = world.blocks.camp[n];
                let t = sight_enter(&o, p, d, false);
                if t <= 1.0 {
                    if let Some(thing) = crafted.iter().find(|x| x.0 == id) {
                        add(Met { what: Target::Crafted(id), full: crash::crafted(thing.1), left: thing.2, across: 1.0, t: t, at: here(t) }, &mut out);
                    }
                }
            }
        }
    }
    out
}

fn same_cut(a: &crate::housewalk::Cut, b: &crate::housewalk::Cut) -> bool {
    a.floor == b.floor && a.along_i == b.along_i && (a.lo - b.lo).abs() < 0.02 && (a.hi - b.hi).abs() < 0.02 && (a.z0 - b.z0).abs() < 0.02 && (a.t0 - b.t0).abs() < 0.02
}

// The part of a heading that goes into the wall a fortification is on.
fn across_fort(world: &World, n: usize, c: f64, s: f64) -> f64 {
    let f = world.doors.forts[n];
    for (i, k) in near_houses(world, f.x, f.y) {
        let h = &world.slots[i].open[k];
        if h.spec.lcx == f.lot_x && h.spec.lcy == f.lot_y {
            return across(h, f.cut.along_i, c, s);
        }
    }
    1.0
}

// The front of a car of this style, which is at height z, in a step of `dt` seconds: what it goes through (walls are broken at once),
// or what it would wear.
pub fn burst(world: &mut World, car: &CarState, style: u8, z: f64, dt: f64, crafted: &[(u32, u8, f64)], out: &mut Vec<Knock>) -> Burst {
    let v = car.speed.abs();
    if v < crash::FROM {
        return Burst::Clear;
    }
    let end = if car.speed < 0.0 { -1.0 } else { 1.0 };
    // the rows are those of the floor before it, if a house is there, else of the ground the car is on
    let front = world_point(car, end * HALF_LENGTH, 0.0);
    let mut level = z;
    let mut near = 1.0e18;
    for (i, k) in near_houses(world, front.0, front.1) {
        let h = &world.slots[i].open[k];
        let d = (h.cx - front.0) * (h.cx - front.0) + (h.cy - front.1) * (h.cy - front.1);
        if d < near && (h.floor_z(0) - z).abs() < 60.0 {
            near = d;
            level = h.floor_z(0);
        }
    }
    let rows = crash::rows(style);
    let reach = v * dt + AHEAD;
    let mut list = met(world, car, level, rows, reach, crafted);
    if list.is_empty() {
        return Burst::Clear;
    }
    // at a slant the other corner meets the same wall a little later: all of it is one blow
    let mut first = 0;
    for n in 1..list.len() {
        if list[n].t < list[first].t {
            first = n;
        }
    }
    let k = list[first].across.max(0.1);
    let spread = (SPREAD * (1.0 - k * k).max(0.0).sqrt() / k).min(SPREAD);
    if spread > 1.0 {
        list = met(world, car, level, rows, reach + spread, crafted);
    }
    let way = {
        let (c, s) = (cos(car.angle as f32) as f64, sin(car.angle as f32) as f64);
        (c * end, s * end)
    };
    let mut worst = 0.0f64;
    for m in list.iter() {
        let blow = crash::blow(style, v * m.across);
        let taken = match m.full {
            Some(full) if blow > 0.0 => full * m.left / blow,
            _ => 1.0e9,
        };
        worst = worst.max(taken);
    }
    if worst <= 1.0 {
        let mut all = true;
        for m in list.iter() {
            let mut knock = Knock { what: m.what, part: ALL, left: 0.0, way: way, at: m.at };
            if let Target::Wall(w) = m.what {
                if world.wall_gone(&w) {
                    continue; // (a window that went with the piece under it)
                }
                knock.left = world.hurt_wall(&w, ALL);
                all = all && knock.left <= 0.0;
            }
            out.push(knock);
        }
        if all {
            return Burst::Through(car.speed * crash::keeps(worst));
        }
        return Burst::Clear; // (as many holes as a world takes: the wall stays)
    }
    let mut wears = Vec::new();
    for m in list.iter() {
        if let Some(full) = m.full {
            let part = crash::blow(style, v * m.across) / full;
            if part > 1.0e-4 {
                wears.push(Knock { what: m.what, part: part, left: m.left, way: way, at: m.at });
            }
        }
    }
    Burst::Holds(wears)
}

// The car has run into what held: each thing takes its blow.
pub(crate) fn wear(world: &mut World, wears: &Vec<Knock>, out: &mut Vec<Knock>) {
    for n in 0..wears.len() {
        let mut knock = wears[n];
        if let Target::Wall(w) = knock.what {
            if world.wall_gone(&w) {
                continue;
            }
            knock.left = world.hurt_wall(&w, knock.part);
        }
        out.push(knock);
    }
}

fn boxed(h: &HouseWalk, b: &Block) -> Obstacle {
    let mut o = Obstacle::new(KIND_BOX);
    let (x, y) = to_world(&h.spec, (b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
    o.x = x;
    o.y = y;
    o.ux = -h.spec.fy;
    o.uy = h.spec.fx;
    o.hu = (b.a1 - b.a0) * 0.5;
    o.hv = (b.f1 - b.f0) * 0.5;
    o.z0 = b.z0;
    o.top = b.z1;
    o
}

// What stands in the way of a car of this style at (x, y) instead of the boxes of the open houses with holes: their walls as they are,
// their furniture, doors and boards, and their stairs. What is over its roof or lower than it rides over is left out.
pub fn rooms(world: &World, x: f64, y: f64, style: u8, out: &mut Rooms) {
    out.lots.clear();
    out.solids.clear();
    out.floors.clear();
    if world.doors.holes.is_empty() {
        return;
    }
    for (i, k) in near_houses(world, x, y) {
        let h = &world.slots[i].open[k];
        if h.holes.is_empty() {
            continue;
        }
        let floor = h.floor_z(0);
        let (low, high) = (floor + RIDES, floor + roof_top(style) - SCRAPES);
        out.lots.push((h.spec.lcx, h.spec.lcy));
        out.floors.push(Floor { x: h.spec.lcx, y: h.spec.lcy, fx: h.spec.fx, fy: h.spec.fy, a0: h.a0, a1: h.a1, f0: h.f0, f1: h.f1, z: floor });
        let add = |b: &Block, solids: &mut Vec<Obstacle>| {
            if b.z1 > low && b.z0 < high {
                solids.push(boxed(h, b));
            }
        };
        for b in h.solid.iter() {
            add(b, &mut out.solids);
        }
        for b in h.pieces.iter() {
            add(b, &mut out.solids);
        }
        for n in 0..h.doors.len() {
            if let Some(b) = h.door_block(n) {
                add(&b, &mut out.solids);
            }
        }
        for b in h.boards.iter() {
            if b.body {
                add(&b.b, &mut out.solids);
            }
        }
        for f in h.stairs.iter() {
            if f.floor == 0 {
                add(&f.b, &mut out.solids);
            }
        }
    }
}

impl Survival {
    // The crafted things that a car could run into, with their kinds and what is left of them.
    pub(crate) fn car_crafted(&self, out: &mut Vec<(u32, u8, f64)>) {
        out.clear();
        for p in self.craft.props.iter() {
            if crash::crafted(p.kind).is_some() {
                out.push((p.id, p.kind, p.hp / camp::bears(p.kind)));
            }
        }
    }

    // The driver is hurt by the car they sit in: stopping too fast, or burning. Its shelter is from bites, and counts for nothing here.
    pub(crate) fn car_hurts(&mut self, damage: f64, at: (f64, f64, f64), felt: bool) {
        if self.dead || damage <= 0.0 {
            return;
        }
        self.lying = false;
        self.needs.hurt(damage);
        if self.needs.dead() {
            self.needs.end = End::Killed;
        }
        if felt {
            self.event(EventKind::Hurt, at.0, at.1, at.2, damage);
        }
    }

    // What has happened to the cars in this frame, and to whoever sits in one.
    pub(crate) fn car_step(&mut self, world: &mut World, cars: &Cars, dt: f64) {
        if let Some(d) = cars.driven {
            let at = (d.state.x, d.state.y, d.z);
            let burns = d.cond.dead;
            if burns >= crash::CATCHES && burns < crash::BURNS {
                if burns - dt < crash::CATCHES {
                    self.event(EventKind::CarBurns, at.0, at.1, at.2, 0.0);
                }
                // (it is felt once a second, not sixty times)
                let felt = burns.floor() > (burns - dt).floor();
                self.car_hurts(crash::SCORCHES * dt, at, false);
                if felt && !self.dead {
                    self.event(EventKind::Hurt, at.0, at.1, at.2, crash::SCORCHES);
                }
            }
            self.car_hurts(cars.hurt, at, true);
        }
        for e in cars.dies.iter() {
            self.event(EventKind::CarDies, e.0, e.1, e.2, if e.3 { 1.0 } else { 0.0 });
        }
        self.crash_step(world, cars);
    }

    // What the car did in its step (cars.struck): the things are broken, and the walls it has broken fall. Walls last, for what hangs on
    // them falls with them, and forts and blocks from the last to the first, so that the numbers of the others stay.
    fn crash_step(&mut self, world: &mut World, cars: &Cars) {
        if cars.struck.is_empty() {
            return;
        }
        let rank = |k: &Knock| match k.what {
            Target::Fort(i) => 1000000 + i,
            Target::Block(i) => 2000000 + i,
            Target::Wall(_) => 0,
            _ => 3000000,
        };
        let mut list = cars.struck.clone();
        list.sort_by(|a, b| rank(b).cmp(&rank(a)));
        for k in list.iter() {
            match k.what {
                Target::Door(d) => {
                    self.harm(world, Harmed::Door(d, k.way), k.part, By::Car);
                }
                Target::Fort(i) => {
                    self.harm(world, Harmed::Fort(i), k.part.min(1.0), By::Car);
                }
                Target::Block(i) => {
                    self.harm(world, Harmed::Block(i), k.part, By::Car);
                }
                Target::Piece(m) => {
                    self.harm(world, Harmed::Piece(m, k.way), k.part, By::Car);
                }
                Target::Crafted(id) => {
                    self.harm(world, Harmed::Crafted(id), k.part, By::Car);
                }
                Target::Wall(m) => {
                    self.breaking.by = Some(By::Car);
                    if k.left > 0.0 {
                        self.debris.burst(k.at, k.way, 2, 4.0, m.stuff);
                    } else {
                        self.wall_gave(world, &m, k.way);
                    }
                    self.breaking.by = None;
                }
            }
        }
    }
}

impl Game {
    // The console's word `wreck`: the standing car nearest to X Y, or without them the driven one, is PERCENT whole; at 0, SECONDS after
    // its engine died.
    pub fn wreck_word(&mut self, arg: &str) -> String {
        const SAYS: &str = "wreck PERCENT, or wreck X Y PERCENT (and at 0: the seconds it has burnt)";
        let mut v: Vec<f64> = Vec::new();
        for w in arg.split_whitespace() {
            match w.parse::<f64>() {
                Ok(n) => v.push(n),
                Err(_) => return SAYS.to_string(),
            }
        }
        let cars = match self.cars.as_mut() {
            Some(c) => c,
            None => return "no cars here".to_string(),
        };
        let driven = cars.driven.map(|d| (d.state.x, d.state.y));
        let (at, part, dead) = match (v.len(), driven) {
            (1, Some(at)) => (Some(at), v[0], 0.0),
            (3, _) | (4, _) => (cars.nearest(v[0], v[1]), v[2], if v.len() == 4 { v[3] } else { 0.0 }),
            _ => return SAYS.to_string(),
        };
        match at {
            Some(at) if cars.set_whole(&mut self.world, at.0, at.1, part / 100.0, dead) => format!("the car at {} {} is {} of 100 whole", at.0 as i64, at.1 as i64, part as i64),
            _ => "no car there that can be harmed".to_string(),
        }
    }
}
