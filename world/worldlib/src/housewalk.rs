// housewalk - a house one can walk into (docs/design/houses.md): its plan stretched over the house's footprint as walls with holes,
// floors, stairs and doorsteps, and what walkers and the camera ask of them. interior.rs draws the same lists, so what is seen and what
// stops you cannot disagree. Everything is in the house's own frame: `a` across the front, `f` forward (both game units from the lot's
// origin, as town.rs has it), and the height in game units.

use worldgen::edits::{Edits, PiecePlace, PieceRemoval, ALL_FURNITURE};
use worldgen::furnish::{self, furnish_room, stands_on, Piece, Trouble, OF_SEED, PLACED, REMOVED};
use worldgen::hash::{hash2, Seed};
use worldgen::houseplan::{HousePlan, OPEN_FRONT, OPEN_WINDOW};
use worldgen::organic_rng::{js_cos, js_sin};
use worldgen::terrain::Ctx;

use worldgen::houseplanner::house_plan;
use crate::barn;
use crate::pieces::furniture_stamp;
use crate::survive_fortify::Board;
use crate::doors::{hole, Door, Doors, FRONT_HALF};
use crate::flats;
use crate::furniture::piece_box;
use crate::ladders::Mount;
use crate::premises;
use crate::sites;
use crate::stairlooks;
use crate::stairs;
pub use crate::stairs::Flight;
use crate::town::{self, HouseSpec};

pub const OUTER_T: f64 = 12.0; // wall thickness, outer and inner
pub const INNER_T: f64 = 6.0;
pub const DOOR_MIN: f64 = 40.0; // the figure is 24 across and most zombies 26 to 38
pub const DOOR_H: f64 = 70.0;
pub const GROUND_UP: f64 = 18.0; // the ground floor above the house's base, as the closed house's door has it
pub const HATCH: i32 = -2; // Cut::side of a trap door: a hole in the floor (its z1), `lo` to `hi` along `a` and `t0` to `t1` along `f`; its storey is none of the house's
pub const STEP_UP: f64 = 24.0; // the most a walker steps up
pub const HEAD: f64 = 40.0; // what starts lower than this above a walker's feet is in its way
pub const SLAB: f64 = 6.0; // between a ceiling and the floor above
pub const RAIL_H: f64 = 30.0;
pub const HUNG_T: f64 = 14.0; // how thick a flight is that stands over another
pub const PLATFORM: f64 = 30.0; // the depth of the top step outside a door
pub const TREAD_RUN: f64 = 16.0; // the depth of each step below it
const FOLLOW_IN: f64 = 40.0; // the camera follows the figure through an outer door until the figure is this far in
const CELL_MIN: f64 = 13.0; // a house whose cells would be narrower stays closed (the shallowest a town has are 320 deep: 13.3)
const PAINT_GAP: f64 = 3.5; // more room for the camera before a frame or sill: the richer look leaves out plain paint nearer to the lens than 11 (look.frag)
const EDGE: f64 = 1.0; // a doorstep reaches this far into the wall, so that it joins the floor inside

// A box in the house's frame.
#[derive(Clone, Copy)]
pub struct Block {
    pub a0: f64,
    pub a1: f64,
    pub f0: f64,
    pub f1: f64,
    pub z0: f64,
    pub z1: f64,
}

impl Block {
    pub fn new(a0: f64, a1: f64, f0: f64, f1: f64, z0: f64, z1: f64) -> Block {
        Block { a0: a0, a1: a1, f0: f0, f1: f1, z0: z0, z1: z1 }
    }

    pub fn has(&self, a: f64, f: f64) -> bool {
        a >= self.a0 && a <= self.a1 && f >= self.f0 && f <= self.f1
    }
}

// A whole wall of one storey, holes not yet cut. `along_i`: it runs along `a`.
#[derive(Clone, Copy)]
pub struct WallRun {
    pub floor: usize,
    pub along_i: bool,
    pub b: Block,
}

// A hole in a wall: from `lo` to `hi` along it, through its whole thickness `t0` to `t1`, from height z0 to z1. `side`: the face of the
// footprint it is in (0 back, 1 front, 2 the low `a` end, 3 the high one), or -1 for an inner wall.
#[derive(Clone, Copy)]
pub struct Cut {
    pub floor: usize,
    pub door: bool,
    pub front: bool,
    pub along_i: bool,
    pub lo: f64,
    pub hi: f64,
    pub t0: f64,
    pub t1: f64,
    pub z0: f64,
    pub z1: f64,
    pub side: i32,
}

impl Cut {
    // Is a point of the plan inside the hole's footprint?
    pub fn covers(&self, a: f64, f: f64) -> bool {
        let (u, v) = if self.along_i { (a, f) } else { (f, a) };
        u > self.lo && u < self.hi && v > self.t0 && v < self.t1
    }
}

// The steps outside an outer door, down to the ground.
#[derive(Clone, Copy)]
pub struct DoorStep {
    pub side: i32,
    pub mid: f64,  // the door's middle, along the wall
    pub half: f64, // and half its width
    pub face: f64, // the wall's outer face
    pub g: f64,    // the ground there
    pub n: usize,  // steps below the top one
}

impl DoorStep {
    pub fn out(&self) -> f64 {
        if self.side == 1 || self.side == 3 {
            1.0
        } else {
            -1.0
        }
    }

    // The distance out from the wall at which the slope meets the ground.
    pub fn end(&self) -> f64 {
        PLATFORM + TREAD_RUN * ((self.n + 1) as f64)
    }

    // The box of the steps from `u0` to `u1` out from the wall, `extra` wider than the door on either side.
    pub fn slab(&self, u0: f64, u1: f64, extra: f64, z0: f64, z1: f64) -> Block {
        let v0 = self.face + self.out() * u0;
        let v1 = self.face + self.out() * u1;
        let lo = self.mid - self.half - extra;
        let hi = self.mid + self.half + extra;
        if self.side < 2 {
            Block::new(lo, hi, v0.min(v1), v0.max(v1), z0, z1)
        } else {
            Block::new(v0.min(v1), v0.max(v1), lo, hi, z0, z1)
        }
    }

    fn height(&self, a: f64, f: f64, sill: f64) -> Option<f64> {
        let (along, across) = if self.side < 2 { (a, f) } else { (f, a) };
        let u = (across - self.face) * self.out();
        if u < -EDGE || u > self.end() || (along - self.mid).abs() > self.half + 17.0 {
            return None;
        }
        if u <= PLATFORM {
            return Some(sill);
        }
        Some(sill + (self.g - sill) * (u - PLATFORM) / (self.end() - PLATFORM))
    }
}

pub struct HouseWalk {
    pub spec: HouseSpec,
    pub cx: f64, // the middle of the footprint in the world, and how far anything of the house reaches from it
    pub cy: f64,
    pub reach: f64,
    pub a0: f64, // the footprint
    pub a1: f64,
    pub f0: f64,
    pub f1: f64,
    pub storeys: usize,
    pub over: f64, // how far the top storey stands out over the others (a control tower's cab; no house)
    pub floor_y: f64, // the foot of the outer walls, below the ground
    pub rich: bool,
    pub walls: Vec<WallRun>,
    pub cols: Vec<Vec<(f64, f64, Option<usize>)>>, // cached breakwall columns per wall
    pub cuts: Vec<Cut>,
    pub stairs: Vec<Flight>,
    pub holes: Vec<Cut>,    // the pieces of its walls that are broken (breakwall.rs), windows among them; none of them is in `cuts`
    pub ways: Vec<Cut>,     // and where one can walk through them
    pub roofs: Vec<crate::roofs::RoofHole>, // the holes in its roof, and in the ceiling of its top storey under them (roofs.rs)
    pub solid: Vec<Block>,  // walls with the doorways cut out of them, what is over the doorways, and door leaves standing free
    pub partitions: Vec<Block>, // walls of a house's own making that no sight goes through (church.rs: its tower's), in `solid` too
    pub rails: Vec<WallRun>, // round the stair holes (floor: the storey they stand on)
    pub floors: Vec<Block>, // what is stood on indoors: z1 the floor, z0 the ceiling below it
    pub cover: Vec<Block>,  // only the camera minds these: the top ceiling, the roof over the front door, the treads
    pub trim: Vec<Block>,   // and the frames and sills of the outer walls
    pub steps: Vec<DoorStep>,
    pub leaves: Vec<WallRun>, // the door leaves, standing open for good (none where doors work)
    pub boards: Vec<Board>,   // and what they are made fast with (survive_fortify.rs)
    pub doors: Vec<Door>,     // the doors that work (doors.rs; none without Doors::worked)
    pub pieces: Vec<Block>,   // the furniture that stops a walker
    pub tris: u32,           // triangles drawn for the inside and the openings
    pub ladders: Vec<Mount>, // and what they lead to (ladders.rs): what is stood on up there, z1 its top,
    pub decks: Vec<Block>,
    pub edges: Vec<Block>,   // and what holds a walker there
    pub well: Option<Block>, // the shaft between the hut and the bunker under it (bunker.rs), in either of them: z1 the hut's floor
    pub buried: bool,        // and is this the bunker? The ground over it is nobody's roof
    pub lids: usize,         // so many of the first in `cover` are the top ceiling
    pub hollow: bool,        // furniture that opens is meshed without its fronts (where doors work; survive_loot.rs draws them)
}

// A house's frame and the world's.
pub fn to_local(s: &HouseSpec, x: f64, y: f64) -> (f64, f64) {
    let dx = x - s.lcx;
    let dy = y - s.lcy;
    (-s.fy * dx + s.fx * dy, s.fx * dx + s.fy * dy)
}

pub fn to_world(s: &HouseSpec, a: f64, f: f64) -> (f64, f64) {
    (s.lcx - s.fy * a + s.fx * f, s.lcy + s.fx * a + s.fy * f)
}

// The planner's size for a house: modules along the front.
pub fn modules_for(s: &HouseSpec) -> i32 {
    if s.storeys == 1 && s.w < 620.0 {
        2
    } else {
        3
    }
}

// May the house be walked into at all? Every house of the towns may; one too small for its plan's cells would stay closed.
pub fn may_open(s: &HouseSpec) -> bool {
    !worldgen::civic::planned(s.civic) || s.storeys >= 1 && s.storeys <= 3 && s.w / ((12 * modules_for(s)) as f64) >= CELL_MIN && s.d / 24.0 >= CELL_MIN
}

// The seed of a house's plan: the lot's.
pub fn house_seed(seed: &Seed, s: &HouseSpec) -> u32 {
    let mut key = seed.key();
    key.word("house");
    key.int(s.lcx.floor() as i64);
    key.int(s.lcy.floor() as i64);
    key.hash()
}

// The one place the planner is asked for a plan.
pub fn make_plan(seed: &Seed, s: &HouseSpec) -> HousePlan {
    if sites::of_sites(s.civic) {
        return sites::plan(s);
    }
    if !worldgen::civic::planned(s.civic) {
        return crate::civic::plan(s);
    }
    let plan = house_plan(house_seed(seed, s), modules_for(s), s.storeys);
    let mut door = 0.0;
    for n in 0..plan.floors[0].openings.len() {
        let o = plan.floors[0].openings[n];
        if o.kind == OPEN_FRONT {
            door = (o.from + o.to) * 0.5 - (plan.cw as f64) * 0.5;
        }
    }
    // the door on the side the closed house has it
    if door * (s.door() - s.shift) < 0.0 {
        return plan.mirrored();
    }
    plan
}

// Can the house be built to this plan?
pub fn fits(s: &HouseSpec, p: &HousePlan) -> bool {
    p.cw > 0 && p.ch > 0 && s.w / (p.cw as f64) >= CELL_MIN && s.d / (p.ch as f64) >= CELL_MIN && p.floors.len() >= (s.storeys as usize)
}

// The middle of a piece of the house in the world: what a furniture line names it by.
pub fn piece_at(s: &HouseSpec, p: &Piece) -> (f64, f64) {
    to_world(s, s.shift - s.w * 0.5 + p.x, s.front_b - s.d + p.y)
}

// How far (x, y) is from the house's footprint, 0 in it. A control tower's cab counts.
pub fn footprint_away(s: &HouseSpec, x: f64, y: f64) -> f64 {
    let (a, f) = to_local(s, x, y);
    let over = sites::over(s);
    let da = ((a - s.shift).abs() - s.w * 0.5 - over).max(0.0);
    let df = ((f - (s.front_b - s.d * 0.5)).abs() - s.d * 0.5 - over).max(0.0);
    (da * da + df * df).sqrt()
}

// The way a quarter turn of the house looks in the world, as a vector (Piece::turn: 0 the front of the house).
pub fn looks(s: &HouseSpec, turn: u8) -> (f64, f64) {
    let (a, f) = furnish::front_of(turn);
    (-s.fy * a + s.fx * f, s.fx * a + s.fy * f)
}

// The house's quarter turn nearest to `degrees` of the world (0 east, 90 south).
pub fn quarter(s: &HouseSpec, degrees: f64) -> u8 {
    let t = degrees * (3.141592653589793 / 180.0);
    let (x, y) = (js_cos(t), js_sin(t));
    let (mut turn, mut best) = (0u8, -2.0);
    for q in 0..4u8 {
        let (vx, vy) = looks(s, q);
        if vx * x + vy * y > best {
            turn = q;
            best = vx * x + vy * y;
        }
    }
    turn
}

// The furniture of one room of an open house, added to `out`; `seed` is the house's.
fn furnish_one(plan: &HousePlan, s: &HouseSpec, seed: u32, k: usize, r: usize, out: &mut Vec<Piece>) {
    if sites::of_sites(s.civic) {
        sites::furnish(s, seed, k, r, out);
    } else if flats::is(s.civic) {
        flats::furnish(plan, s, seed, k, r, out);
    } else if crate::lodge::is(s.civic) {
        crate::lodge::furnish(plan, s, seed, k, r, out);
    } else if crate::wharf::is(s.civic) {
        crate::wharf::furnish(plan, s, seed, k, r, out);
    } else if !worldgen::civic::planned(s.civic) {
        crate::civic::furnish(s, seed, k, r, out);
    } else {
        furnish_room(plan, s.w, s.d, seed, k, r, out);
    }
}

// Does a furniture line name this piece of the house: by its floor, and by its kind and middle, or by the house's footprint
// (`remove furniture`)?
pub fn names_piece(s: &HouseSpec, g: &PieceRemoval, p: &Piece) -> bool {
    if g.floor != 0 && p.floor + 1 != g.floor as usize {
        return false;
    }
    if g.kind == ALL_FURNITURE {
        return footprint_away(s, g.x, g.y) <= 0.0;
    }
    if p.kind != g.kind {
        return false;
    }
    let (x, y) = piece_at(s, p);
    (x - g.x) * (x - g.x) + (y - g.y) * (y - g.y) <= g.r * g.r
}

// A plan kept while its chunk is near.
pub struct PlanSlot {
    pub x: f64, // the lot's origin, which names the house
    pub y: f64,
    pub cx: i32, // the chunk it belongs to
    pub cy: i32,
    pub plan: HousePlan,
    pub pieces: Vec<Piece>, // the furniture of the rooms done so far, storey by storey
    pub floor: usize,       // the next room to furnish; past the last storey when all are done
    pub room: usize,
    pub spec: HouseSpec,
    pub stamp: u32,         // World::edits_stamp of the edits applied to the pieces, NOT_APPLIED while some have had none
    pub(crate) laid: u32,   // shelves::furniture_stamp of the pieces: made anew by whatever changes them, as it is asked for at every step
    pub(crate) lost: Vec<Piece>, // the pieces the player broke (wreck.rs), and what stood on them
    seed: u32,              // the house's
}

pub(crate) const NOT_APPLIED: u32 = u32::MAX;

impl PlanSlot {
    pub fn new(seed: &Seed, s: &HouseSpec, cx: i32, cy: i32) -> PlanSlot {
        PlanSlot { x: s.lcx, y: s.lcy, cx: cx, cy: cy, plan: make_plan(seed, s), pieces: Vec::new(), floor: 0, room: 0, spec: *s, stamp: NOT_APPLIED, laid: 0, lost: Vec::new(), seed: house_seed(seed, s) }
    }

    pub fn ready(&self) -> bool {
        self.floor >= self.plan.floors.len()
    }

    // The edit file's furniture lines on the furnished house: marks on the seed's list and the placed pieces after it, always from
    // the start, so that doing it again with other lines is as good as the first time. What the seed put on a removed piece goes with
    // it. `stamp`: World::edits_stamp of these edits.
    pub fn apply(&mut self, edits: &Edits, stamp: u32) {
        self.stamp = stamp;
        self.cut_placed();
        for n in 0..self.pieces.len() {
            self.pieces[n].state = OF_SEED;
        }
        if edits.pieces_gone.len() > 0 {
            self.mark(edits);
        }
        for i in 0..edits.pieces_placed.len() {
            if let Some(p) = self.placed_piece(&edits.pieces_placed[i]) {
                self.pieces.push(p);
            }
        }
        self.laid = furniture_stamp(&self.pieces);
    }

    // Takes the placed pieces off the end of the list: the seed's keep their places in it.
    fn cut_placed(&mut self) {
        while self.pieces.len() > 0 && self.pieces[self.pieces.len() - 1].state == PLACED {
            self.pieces.pop();
        }
    }

    fn mark(&mut self, edits: &Edits) {
        for n in 0..self.pieces.len() {
            let p = self.pieces[n];
            if edits.pieces_gone.iter().any(|g| names_piece(&self.spec, g, &p)) {
                self.pieces[n].state = REMOVED;
            }
        }
        for n in 0..self.pieces.len() {
            let q = self.pieces[n];
            if self.pieces.iter().any(|p| p.state == REMOVED && stands_on(&q, p)) {
                self.pieces[n].state = REMOVED;
            }
        }
    }

    // How far the walls of storey k stand out beyond the footprint: the control tower's cab.
    pub fn over(&self, k: usize) -> f64 {
        if k + 1 == self.spec.storeys as usize {
            sites::over(&self.spec)
        } else {
            0.0
        }
    }

    // The piece a `place` line puts into this house; None when the line's place is not in its footprint or it has no such floor.
    // The same line gives the same piece, however far the house is furnished.
    pub fn placed_piece(&self, line: &PiecePlace) -> Option<Piece> {
        let s = self.spec;
        let k = line.floor as usize - 1;
        if footprint_away(&s, line.x, line.y) > 0.0 || k >= s.storeys as usize || k >= self.plan.floors.len() {
            return None;
        }
        let (a, f) = to_local(&s, line.x, line.y);
        let (x, y) = (a - s.shift + s.w * 0.5, f - s.front_b + s.d);
        let turn = quarter(&s, line.turn);
        let (hx, hy) = if turn % 2 == 0 { (line.wide * 0.5, line.deep * 0.5) } else { (line.deep * 0.5, line.wide * 0.5) };
        let planned = worldgen::civic::homes(s.civic);
        let room = furnish::room_of(&self.plan, s.w, s.d, self.over(k), planned, k, x, y);
        let tint = match line.look {
            Some(t) => t,
            None => {
                if planned {
                    furnish::piece_tint(self.seed, k, room, line.kind)
                } else {
                    self.public_tint(k, room, line.kind)
                }
            }
        };
        // (the colour seed this house's own pieces have, by calculation: it may have none)
        let house = if planned { furnish::house_colour(self.seed) } else { self.seed };
        Some(Piece { kind: line.kind, floor: k, room: room, x: x, y: y, hx: hx, hy: hy, base: if furnish::may_rise(line.kind) { line.up } else { 0.0 }, height: line.high, turn: turn, blocks: furnish::blocks(line.kind), house: house, tint: tint, state: PLACED })
    }

    // A public building's tints go by the place in its list: that of its own piece of the kind, in the room if it has one there.
    fn public_tint(&self, k: usize, room: usize, kind: u8) -> u32 {
        let mut all: Vec<Piece> = Vec::new();
        for f in 0..self.plan.floors.len() {
            for r in 0..self.plan.floors[f].rooms.len() {
                furnish_one(&self.plan, &self.spec, self.seed, f, r, &mut all);
            }
        }
        let mut tint = None;
        for i in 0..all.len() {
            let p = all[i];
            if p.kind == kind && p.floor == k && p.room == room {
                return p.tint;
            }
            if p.kind == kind && tint.is_none() {
                tint = Some(p.tint);
            }
        }
        match tint {
            Some(t) => t,
            None => furnish::piece_tint(self.seed, k, room, kind),
        }
    }

    // What is wrong with `p` where it stands in this house (furnish::trouble); `me` is its place in the list, or past the end.
    pub fn trouble(&self, me: usize, p: Piece) -> Vec<Trouble> {
        furnish::trouble(&self.plan, self.spec.w, self.spec.d, self.over(p.floor), worldgen::civic::homes(self.spec.civic), &self.pieces, me, p)
    }

    // Furnishes one more room.
    pub fn furnish_next(&mut self, seed: &Seed, s: &HouseSpec) {
        if self.ready() {
            return;
        }
        if self.room < self.plan.floors[self.floor].rooms.len() {
            // (a public building's tints go by the place in the list: the seed's pieces come first, and the edits after)
            self.cut_placed();
            furnish_one(&self.plan, s, house_seed(seed, s), self.floor, self.room, &mut self.pieces);
            self.room += 1;
            self.stamp = NOT_APPLIED; // the new pieces have not had the edits
            self.laid = furniture_stamp(&self.pieces);
        }
        if self.room >= self.plan.floors[self.floor].rooms.len() {
            self.floor += 1;
            self.room = 0;
        }
    }
}

// The house's slot, whether or not it is ready.
pub fn find_plan(plans: &Vec<PlanSlot>, s: &HouseSpec) -> Option<usize> {
    for i in 0..plans.len() {
        if plans[i].x == s.lcx && plans[i].y == s.lcy {
            return Some(i);
        }
    }
    None
}

// Splits the stretch lo..hi by a hole from c0 to c1.
fn minus(pieces: &mut Vec<(f64, f64)>, c0: f64, c1: f64) {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for k in 0..pieces.len() {
        let (lo, hi) = pieces[k];
        if c1 <= lo || c0 >= hi {
            out.push((lo, hi));
            continue;
        }
        if c0 - lo > 0.01 {
            out.push((lo, c0));
        }
        if hi - c1 > 0.01 {
            out.push((c1, hi));
        }
    }
    *pieces = out;
}

// The floors `rects` with the hole `h` cut out of them: what is left of each on the four sides of it.
pub(crate) fn less_rect(rects: &Vec<Block>, h: &Block) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    for q in 0..rects.len() {
        let r = rects[q];
        if h.a1 <= r.a0 || h.a0 >= r.a1 || h.f1 <= r.f0 || h.f0 >= r.f1 {
            out.push(r);
            continue;
        }
        if h.a0 - r.a0 > 0.01 {
            out.push(Block::new(r.a0, h.a0, r.f0, r.f1, r.z0, r.z1));
        }
        if r.a1 - h.a1 > 0.01 {
            out.push(Block::new(h.a1, r.a1, r.f0, r.f1, r.z0, r.z1));
        }
        let lo = h.a0.max(r.a0);
        let hi = h.a1.min(r.a1);
        if h.f0 - r.f0 > 0.01 {
            out.push(Block::new(lo, hi, r.f0, h.f0, r.z0, r.z1));
        }
        if r.f1 - h.f1 > 0.01 {
            out.push(Block::new(lo, hi, h.f1, r.f1, r.z0, r.z1));
        }
    }
    out
}

// Pushes a disc of radius r at (a, f) out of a box's plan. True if it moved.
pub(crate) fn push_rect(a: &mut f64, f: &mut f64, r: f64, b: &Block) -> bool {
    let ea = *a - (*a).max(b.a0).min(b.a1);
    let ef = *f - (*f).max(b.f0).min(b.f1);
    let d2 = ea * ea + ef * ef;
    if d2 > 1.0e-12 {
        if d2 >= r * r {
            return false;
        }
        let d = d2.sqrt();
        *a += ea / d * (r - d);
        *f += ef / d * (r - d);
        return true;
    }
    // inside: out through the nearest side, and r beyond it
    let left = *a - b.a0;
    let right = b.a1 - *a;
    let back = *f - b.f0;
    let front = b.f1 - *f;
    let m = left.min(right).min(back).min(front);
    if m == left {
        *a = b.a0 - r;
    } else if m == right {
        *a = b.a1 + r;
    } else if m == back {
        *f = b.f0 - r;
    } else {
        *f = b.f1 + r;
    }
    true
}

// The box of a piece in its house's frame, heights as the world has them: what stops a walker, and what a look meets.
pub fn piece_block(s: &HouseSpec, p: &Piece) -> Block {
    let b = piece_box(p, sites::storey(s.civic));
    let (a0, f0, z) = (s.shift - s.w * 0.5, s.front_b - s.d, s.base + GROUND_UP);
    Block::new(a0 + b.x0, a0 + b.x1, f0 + b.y0, f0 + b.y1, z + b.z0, z + b.z1)
}

// Does a walker (a disc of radius r at (a, f), feet at z) stand in a piece's box, so that `HouseWalk::push` moves it?
pub fn holds(b: &Block, a: f64, f: f64, z: f64, r: f64) -> bool {
    let ea = a - a.max(b.a0).min(b.a1);
    let ef = f - f.max(b.f0).min(b.f1);
    z + HEAD > b.z0 && z < b.z1 - 1.0 && ea * ea + ef * ef < r * r
}

const TOUCH: f64 = 1.5; // game units: so near the camera goes past a thing that is beside the figure,
const BESIDE: f64 = 5.0; // which is one no farther than this beyond what the camera keeps from everything
const FAR: f64 = 1.0e9; // wherever it is

// Where the segment from p to q (a, f, height) first enters the box grown by `g`, as a fraction of it; 2 if it does not.
pub(crate) fn enter_box(p: [f64; 3], q: [f64; 3], b: &Block, g: f64) -> f64 {
    let lo = [b.a0 - g, b.f0 - g, b.z0 - g];
    let hi = [b.a1 + g, b.f1 + g, b.z1 + g];
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    for k in 0..3 {
        let d = q[k] - p[k];
        if d.abs() < 1.0e-9 {
            if p[k] <= lo[k] || p[k] >= hi[k] {
                return 2.0;
            }
            continue;
        }
        let mut u = (lo[k] - p[k]) / d;
        let mut v = (hi[k] - p[k]) / d;
        if u > v {
            let w = u;
            u = v;
            v = w;
        }
        t0 = t0.max(u);
        t1 = t1.min(v);
        if t0 >= t1 {
            return 2.0;
        }
    }
    t0
}

// Where the line from p to q comes out of the box grown by g, for one that goes through it: the fraction of it, more than 1 if q is in it.
fn leave_box(p: [f64; 3], q: [f64; 3], b: &Block, g: f64) -> f64 {
    let lo = [b.a0 - g, b.f0 - g, b.z0 - g];
    let hi = [b.a1 + g, b.f1 + g, b.z1 + g];
    let mut out = 2.0f64;
    for k in 0..3 {
        let d = q[k] - p[k];
        if d > 1.0e-9 {
            out = out.min((hi[k] - p[k]) / d);
        } else if d < -1.0e-9 {
            out = out.min((lo[k] - p[k]) / d);
        }
    }
    out
}

// How far the camera may go from the figure, for the walls and things of the houses.
pub struct Way {
    pub free: f64,  // to here nothing is met: `grow` is kept from what is ahead, less from what is beside the figure already,
    pub past: Vec<(f64, f64)>, // which it goes past: it may not come to rest from here to here
    pub tight: f64, // where that comes to nothing: no nearer to any of it than the figure is
}

impl Way {
    pub fn open() -> Way {
        Way { free: 1.0, past: Vec::new(), tight: 1.0 }
    }

    // Where it comes to rest if nothing else lets it farther than `most`.
    pub fn far(&self, most: f64) -> f64 {
        let mut t = self.free.min(most);
        let mut again = true;
        while again {
            again = false;
            for i in 0..self.past.len() {
                let (from, to) = self.past[i];
                if t > from && t < to {
                    t = from;
                    again = true;
                }
            }
        }
        t.max(self.tight.min(most))
    }
}

// How far a point (a, f, height) is outside a box, along the axis it is farthest out on: 0 in it.
fn box_gap(p: [f64; 3], b: &Block) -> f64 {
    let ea = (b.a0 - p[0]).max(p[0] - b.a1);
    let ef = (b.f0 - p[1]).max(p[1] - b.f1);
    let ez = (b.z0 - p[2]).max(p[2] - b.z1);
    ea.max(ef).max(ez).max(0.0)
}

impl HouseWalk {
    // The height of storey k's floor.
    pub fn floor_z(&self, k: usize) -> f64 {
        self.spec.level(k as i32) + GROUND_UP
    }

    pub fn top(&self) -> f64 {
        self.spec.base + sites::height(&self.spec)
    }

    pub fn ceil_z(&self, k: usize) -> f64 {
        if k + 1 < self.storeys {
            self.floor_z(k + 1) - SLAB
        } else {
            self.top() - 1.0
        }
    }

    // The walls of storey k run from here to here.
    pub fn wall_z0(&self, k: usize) -> f64 {
        if k == 0 {
            self.floor_y
        } else {
            self.floor_z(k)
        }
    }

    pub fn wall_z1(&self, k: usize) -> f64 {
        if k + 1 < self.storeys {
            self.floor_z(k + 1)
        } else {
            self.top()
        }
    }

    // Every way through a wall: the holes in it, doorways among them, and then those broken into it.
    pub fn passages(&self) -> usize {
        self.cuts.len() + self.ways.len()
    }

    pub fn passage(&self, n: usize) -> Cut {
        if n < self.cuts.len() { self.cuts[n] } else { self.ways[n - self.cuts.len()] }
    }

    // Is there a wall of storey k at a point of the plan (holes not considered)?
    pub fn wall_at(&self, k: usize, a: f64, f: f64) -> bool {
        for i in 0..self.walls.len() {
            if self.walls[i].floor == k && self.walls[i].b.has(a, f) {
                return true;
            }
        }
        false
    }

    pub fn inside_footprint(&self, a: f64, f: f64) -> bool {
        a >= self.a0 && a <= self.a1 && f >= self.f0 && f <= self.f1
    }

    // Is (x, y, z) indoors?
    pub fn indoors(&self, x: f64, y: f64, z: f64) -> bool {
        if crate::church::in_tower(&self.spec, x, y, z) {
            return true; // (over the eaves, inside its tower)
        }
        let (a, f) = to_local(&self.spec, x, y);
        if let Some(w) = self.well {
            if w.has(a, f) && z > w.z0 && z <= w.z1 {
                return true;
            }
        }
        let m = if self.over > 0.0 && z > self.floor_z(self.storeys - 1) - SLAB { self.over } else { 0.0 };
        a >= self.a0 - m && a <= self.a1 + m && f >= self.f0 - m && f <= self.f1 + m && z > self.spec.base && z < self.top()
    }

    // The footprint of storey k.
    pub fn foot(&self, k: usize) -> (f64, f64, f64, f64) {
        let m = if k + 1 == self.storeys { self.over } else { 0.0 };
        (self.a0 - m, self.a1 + m, self.f0 - m, self.f1 + m)
    }

    // `floor_y`: the foot of the outer walls. `rich` picks the window's height (the closed house's in the same look). `doors`: whether
    // they work, and how they were left.
    pub fn new(ctx: &Ctx, spec: &HouseSpec, plan: &HousePlan, floor_y: f64, rich: bool, doors: &Doors) -> HouseWalk {
        let mut h = HouseWalk::empty(spec, floor_y, rich);
        crate::bunker::dig(&mut h);
        h.add_walls(plan);
        h.add_cuts(plan, doors.worked);
        sites::reshape(&mut h);
        premises::reshape(&mut h);
        barn::reshape(&mut h);
        crate::transmitter::reshape(&mut h); // its ground floor's tall windows
        crate::church::reshape(&mut h); // and a church's
        crate::ship::reshape(&mut h); // the freighter's over her bulwark
        h.add_stairs(plan);
        h.add_holes(doors);
        h.add_roofs(doors);
        h.add_ways(ctx);
        h.add_solid();
        h.add_leaves(doors);
        crate::bunker::hang_hatch(&mut h, doors);
        h.build_columns();
        h.add_floors();
        h.add_rails();
        h.add_steps(ctx);
        h.add_trim();
        h.hollow = doors.worked;
        h.fit_boards(doors);
        h
    }

    // The footprint alone.
    pub fn empty(spec: &HouseSpec, floor_y: f64, rich: bool) -> HouseWalk {
        let a0 = spec.shift - spec.w * 0.5;
        let a1 = spec.shift + spec.w * 0.5;
        let f0 = spec.front_b - spec.d;
        let f1 = spec.front_b;
        let (cx, cy) = town::house_centre(spec);
        let reach = (spec.w * spec.w + spec.d * spec.d).sqrt() * 0.5 + 200.0;
        HouseWalk {
            spec: *spec,
            cx: cx,
            cy: cy,
            reach: reach,
            a0: a0,
            a1: a1,
            f0: f0,
            f1: f1,
            storeys: spec.storeys as usize,
            over: sites::over(spec),
            floor_y: floor_y,
            rich: rich,
            walls: Vec::new(),
            cols: Vec::new(),
            cuts: Vec::new(),
            stairs: Vec::new(),
            holes: Vec::new(),
            ways: Vec::new(),
            roofs: Vec::new(),
            solid: Vec::new(),
            partitions: Vec::new(),
            rails: Vec::new(),
            floors: Vec::new(),
            cover: Vec::new(),
            trim: Vec::new(),
            steps: Vec::new(),
            leaves: Vec::new(),
            boards: Vec::new(),
            doors: Vec::new(),
            pieces: Vec::new(),
            ladders: Vec::new(),
            decks: Vec::new(),
            edges: Vec::new(),
            tris: 0,
            well: None,
            buried: false,
            lids: 1,
            hollow: false,
        }
    }

    // Four outer walls of storey k, `t` thick, round a footprint.
    pub(crate) fn ring(&mut self, k: usize, a0: f64, a1: f64, f0: f64, f1: f64, t: f64) {
        let z0 = self.wall_z0(k);
        let z1 = self.wall_z1(k);
        self.walls.push(WallRun { floor: k, along_i: true, b: Block::new(a0, a1, f0, f0 + t, z0, z1) });
        self.walls.push(WallRun { floor: k, along_i: true, b: Block::new(a0, a1, f1 - t, f1, z0, z1) });
        self.walls.push(WallRun { floor: k, along_i: false, b: Block::new(a0, a0 + t, f0 + t, f1 - t, z0, z1) });
        self.walls.push(WallRun { floor: k, along_i: false, b: Block::new(a1 - t, a1, f0 + t, f1 - t, z0, z1) });
    }

    // What stands out of the outer walls far enough to be in the camera's way: frames and sills (interior.rs, frame), and the porch,
    // end columns and garage doors of a public building (civic.rs, exterior).
    fn add_trim(&mut self) {
        for n in 0..self.cuts.len() {
            let c = self.cuts[n];
            if c.side < 0 || !self.rich || self.window_gone(&c) {
                continue;
            }
            let far = if c.door { 1.5 } else { 3.5 };
            let (v0, v1) = if c.side == 1 || c.side == 3 { (c.t1, c.t1 + far) } else { (c.t0 - far, c.t0) };
            let mut lists = [(c.lo - 8.0, c.hi + 8.0, c.z0 - 3.0, c.z1 + 5.0), (0.0, 0.0, 0.0, 0.0)];
            let mut count = 1;
            if c.door {
                // a frame on either side
                lists = [(c.lo - 5.0, c.lo, c.z0, c.z1 + 5.0), (c.hi, c.hi + 5.0, c.z0, c.z1 + 5.0)];
                count = 2;
            }
            for k in 0..count {
                let (lo, hi, z0, z1) = lists[k];
                self.trim.push(if c.along_i { Block::new(lo, hi, v0, v1, z0, z1) } else { Block::new(v0, v1, lo, hi, z0, z1) });
            }
        }
        // (these have fronts of their own, without them)
        let civic = self.spec.civic;
        if civic == 0 || crate::bunker::is(civic) || crate::premises::is(civic) || crate::flats::is(civic) || crate::barn::is(civic) || crate::lodge::is(civic) || crate::church::is(civic) || crate::sites::of_sites(civic) {
            return;
        }
        let (z, roof) = (self.spec.base, self.top());
        for side in [-1.0, 1.0] {
            let a = self.spec.shift + (self.spec.w * 0.5 - 6.0) * side;
            self.cover.push(Block::new(a - 8.0, a + 8.0, self.f1, self.f1 + 7.0, z + 12.0, roof));
            if self.spec.civic == worldgen::civic::FIRE {
                let u = self.spec.shift + side * self.spec.w * 0.31;
                self.cover.push(Block::new(u - 81.0, u + 81.0, self.f1, self.f1 + 11.0, z + 5.0, z + 119.0));
            }
        }
        if self.spec.civic != worldgen::outposts::WATCH {
            let a = self.spec.shift;
            self.cover.push(Block::new(a - 66.0, a + 66.0, self.f1, self.f1 + 54.0, z + 95.0, z + 104.0));
        }
    }

    // The furniture that stops walkers.
    pub fn add_pieces(&mut self, pieces: &Vec<Piece>) {
        for n in 0..pieces.len() {
            let p = &pieces[n];
            if p.blocks && p.state != REMOVED {
                self.pieces.push(piece_block(&self.spec, p));
            }
        }
    }

    fn cell_a(&self, plan: &HousePlan, i: f64) -> f64 {
        self.a0 + i * self.spec.w / (plan.cw as f64)
    }

    fn cell_f(&self, plan: &HousePlan, j: f64) -> f64 {
        self.f0 + j * self.spec.d / (plan.ch as f64)
    }

    // The four outer walls (the footprint does not change, whatever the plan lists) and the plan's inner ones, which close the corners
    // where they meet.
    fn add_walls(&mut self, plan: &HousePlan) {
        for k in 0..self.storeys {
            let z0 = self.wall_z0(k);
            let z1 = self.wall_z1(k);
            let (a0, a1, f0, f1) = (self.a0, self.a1, self.f0, self.f1);
            self.ring(k, a0, a1, f0, f1, OUTER_T);
            let list = &plan.floors[k].walls;
            for n in 0..list.len() {
                let w = list[n];
                let end = if w.along_i { plan.ch } else { plan.cw } as f64;
                if w.outer || w.at <= 0.01 || w.at >= end - 0.01 {
                    continue;
                }
                let ht = INNER_T * 0.5;
                let b = if w.along_i {
                    let f = self.cell_f(plan, w.at);
                    let lo = (self.cell_a(plan, w.from) - ht).max(a0 + OUTER_T);
                    let hi = (self.cell_a(plan, w.to) + ht).min(a1 - OUTER_T);
                    Block::new(lo, hi, f - ht, f + ht, z0, z1)
                } else {
                    let a = self.cell_a(plan, w.at);
                    let lo = (self.cell_f(plan, w.from) - ht).max(f0 + OUTER_T);
                    let hi = (self.cell_f(plan, w.to) + ht).min(f1 - OUTER_T);
                    Block::new(a - ht, a + ht, lo, hi, z0, z1)
                };
                self.walls.push(WallRun { floor: k, along_i: w.along_i, b: b });
            }
        }
    }

    // The stretch of a wall line around `mid` that no crossing wall interrupts: between the faces of the walls on either side of it.
    fn clear_span(&self, k: usize, along_i: bool, t0: f64, t1: f64, mid: f64) -> (f64, f64) {
        let mut lo = if along_i { self.a0 + OUTER_T } else { self.f0 + OUTER_T };
        let mut hi = if along_i { self.a1 - OUTER_T } else { self.f1 - OUTER_T };
        for i in 0..self.walls.len() {
            let w = self.walls[i];
            if w.floor != k || w.along_i == along_i {
                continue;
            }
            let (u0, u1, v0, v1) = if along_i { (w.b.a0, w.b.a1, w.b.f0, w.b.f1) } else { (w.b.f0, w.b.f1, w.b.a0, w.b.a1) };
            if v1 < t0 - 0.01 || v0 > t1 + 0.01 {
                continue; // it does not reach the line
            }
            let u = (u0 + u1) * 0.5;
            if u < mid {
                lo = lo.max(u1);
            } else {
                hi = hi.min(u0);
            }
        }
        (lo, hi)
    }

    // The plan's openings as holes: doors at least DOOR_MIN wide, widened about their middle but kept between the crossing walls.
    // A front door that works (`worked`) is one leaf wide.
    fn add_cuts(&mut self, plan: &HousePlan, worked: bool) {
        for k in 0..self.storeys {
            let list = &plan.floors[k].openings;
            for n in 0..list.len() {
                let o = list[n];
                let end = if o.along_i { plan.ch } else { plan.cw } as f64;
                let mut side = -1;
                if o.at <= 0.01 {
                    side = if o.along_i { 0 } else { 2 };
                } else if o.at >= end - 0.01 {
                    side = if o.along_i { 1 } else { 3 };
                }
                // an outer door upstairs would be a drop: a window there
                let door = o.kind != OPEN_WINDOW && (side < 0 || k == 0);
                let line = if o.along_i { self.cell_f(plan, o.at) } else { self.cell_a(plan, o.at) };
                let (t0, t1) = if side == 0 || side == 2 {
                    (line, line + OUTER_T)
                } else if side == 1 || side == 3 {
                    (line - OUTER_T, line)
                } else {
                    (line - INNER_T * 0.5, line + INNER_T * 0.5)
                };
                let mut lo = if o.along_i { self.cell_a(plan, o.from) } else { self.cell_f(plan, o.from) };
                let mut hi = if o.along_i { self.cell_a(plan, o.to) } else { self.cell_f(plan, o.to) };
                let mid = (lo + hi) * 0.5;
                if door && hi - lo < DOOR_MIN {
                    lo = mid - DOOR_MIN * 0.5;
                    hi = mid + DOOR_MIN * 0.5;
                }
                if worked && door && o.kind == OPEN_FRONT {
                    lo = mid - FRONT_HALF;
                    hi = mid + FRONT_HALF;
                }
                let (left, right) = self.clear_span(k, o.along_i, t0, t1, mid);
                if lo < left {
                    hi += left - lo;
                    lo = left;
                }
                if hi > right {
                    lo -= hi - right;
                    hi = right;
                }
                lo = lo.max(left);
                if hi - lo < 4.0 {
                    continue;
                }
                let z0;
                let z1;
                if door {
                    z0 = self.floor_z(k);
                    z1 = (z0 + DOOR_H).min(self.ceil_z(k) - 3.0);
                } else {
                    // the closed house's window heights in the same look
                    z0 = self.spec.level(k as i32) + if self.rich { 44.0 } else { 40.0 };
                    z1 = (z0 + if self.rich { 38.0 } else { 34.0 }).min(self.ceil_z(k) - 3.0);
                }
                self.cuts.push(Cut { floor: k, door: door, front: door && o.kind == OPEN_FRONT, along_i: o.along_i, lo: lo, hi: hi, t0: t0, t1: t1, z0: z0, z1: z1, side: side });
            }
        }
    }

    // How far a stair's edge has to come in because a wall of the storey or of the one above stands along it. `along_a`: the edge runs
    // along `a` (at f = v); `dir`: which way is into the rectangle.
    fn inset(&self, k: usize, along_a: bool, v: f64, u0: f64, u1: f64, dir: f64) -> f64 {
        let mut in_by = 0.0f64;
        for i in 0..self.walls.len() {
            let w = self.walls[i];
            if (w.floor != k && w.floor != k + 1) || w.along_i != along_a {
                continue;
            }
            let (p0, p1, q0, q1) = if along_a { (w.b.a0, w.b.a1, w.b.f0, w.b.f1) } else { (w.b.f0, w.b.f1, w.b.a0, w.b.a1) };
            if v < q0 - 0.5 || v > q1 + 0.5 || p1.min(u1) - p0.max(u0) < 8.0 {
                continue;
            }
            let face = if dir > 0.0 { q1 } else { q0 };
            in_by = in_by.max((face - v) * dir);
        }
        in_by
    }

    // Does a flight of storey k stand over or under `b`? (In a fire lookout they take turns from side to side, elsewhere it does.)
    fn flight_at(&self, k: usize, b: &Block) -> bool {
        for n in 0..self.stairs.len() {
            let s = &self.stairs[n];
            if s.floor == k && s.b.a0 < b.a1 && b.a0 < s.b.a1 && s.b.f0 < b.f1 && b.f0 < s.b.f1 {
                return true;
            }
        }
        false
    }

    fn add_stairs(&mut self, plan: &HousePlan) {
        for k in 0..self.storeys - 1 {
            let list = &plan.floors[k].stairs;
            for n in 0..list.len() {
                let s = list[n];
                let mut a0 = self.cell_a(plan, s.rect[0]);
                let mut f0 = self.cell_f(plan, s.rect[1]);
                let mut a1 = self.cell_a(plan, s.rect[2]);
                let mut f1 = self.cell_f(plan, s.rect[3]);
                // the flights of a house are one above the other: all come in by as much, so that each fills the hole of the one below
                let (mut ia0, mut ia1, mut if0, mut if1) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
                for m in 0..self.storeys - 1 {
                    ia0 = ia0.max(self.inset(m, false, a0, f0, f1, 1.0));
                    ia1 = ia1.max(self.inset(m, false, a1, f0, f1, -1.0));
                    if0 = if0.max(self.inset(m, true, f0, a0, a1, 1.0));
                    if1 = if1.max(self.inset(m, true, f1, a0, a1, -1.0));
                }
                a0 += ia0;
                a1 -= ia1;
                f0 += if0;
                f1 -= if1;
                if a1 - a0 < 20.0 || f1 - f0 < 20.0 {
                    continue;
                }
                let b = Block::new(a0, a1, f0, f1, self.floor_z(k), self.floor_z(k + 1));
                let hung = k > 0 && self.flight_at(k - 1, &b);
                let mut q = Flight::new(k, b, s.up, s.form, hung);
                q.open = stairlooks::finish(&self.spec).open() || q.half();
                q.walled = q.half() && !hung && stairlooks::finish(&self.spec) == stairlooks::Finish::Concrete;
                self.dress(&mut q);
                self.stairs.push(q);
            }
        }
    }

    // Where a flight has a banister, and how its foot stands in the room.
    fn dress(&self, q: &mut Flight) {
        let (l, w, k) = (q.run(), q.wide(), q.floor);
        // (a side is open if there is room beside most of it)
        let clear = |u: f64, v: f64| {
            let (a, f) = q.place(u, v);
            self.inside_footprint(a, f) && !self.wall_at(k, a, f)
        };
        let part = |n: usize| 0.1 + 0.2 * (n as f64);
        let free = [
            (0..5).filter(|&n| clear(l * part(n), -5.0)).count() > 1,
            (0..5).filter(|&n| clear(l * part(n), w + 5.0)).count() > 1,
            (0..5).filter(|&n| clear(l + 5.0, w * part(n))).count() > 1,
        ];
        let mut skirt = [false; 3];
        for (e, at) in [(l * 0.5, -5.0), (l * 0.5, w + 5.0), (l + 5.0, w * 0.5)].iter().enumerate() {
            // over the hole of the flight below there is no floor for it to stand on
            let (a, f) = q.place(at.0, at.1);
            skirt[e] = q.hung && !q.round() && !q.half() && free[e] && !self.stairs.iter().any(|o| o.floor + 1 == k && o.b.has(a, f));
        }
        q.rails = free;
        q.skirt = skirt;
        if q.form != worldgen::houseplan::FORM_STRAIGHT || !worldgen::civic::homes(self.spec.civic) {
            return;
        }
        // a home's: round a corner into the room, or two steps out into it, where neither a wall nor a door is near
        let room = |u0: f64, u1: f64, v0: f64, v1: f64, door: f64| {
            let b = q.block(u0, u1, v0, v1, 0.0, 0.0);
            let inside = b.a0 >= self.a0 + OUTER_T && b.a1 <= self.a1 - OUTER_T && b.f0 >= self.f0 + OUTER_T && b.f1 <= self.f1 - OUTER_T;
            let walls = self.walls.iter().any(|x| x.floor == k && x.b.a0 < b.a1 && b.a0 < x.b.a1 && x.b.f0 < b.f1 && b.f0 < x.b.f1);
            let doors = self.cuts.iter().any(|c| {
                let (a0, a1, f0, f1) = if c.along_i { (c.lo, c.hi, c.t0, c.t1) } else { (c.t0, c.t1, c.lo, c.hi) };
                c.door && c.floor == k && a0 - door < b.a1 && b.a0 < a1 + door && f0 - door < b.f1 && b.f0 < f1 + door
            });
            inside && !walls && !doors
        };
        let deep = q.turn_deep();
        let pick = hash2(self.spec.lcx.floor() as i32, self.spec.lcy.floor() as i32, 7310 + k as i32);
        let mut turn = 0;
        if pick < 0.6 && room(-deep - 24.0, -1.0, 1.0, w - 1.0, 30.0) {
            if q.rails[1] && room(-deep, -1.0, w, w + 40.0, 4.0) {
                turn = 1; // entered from the far side: the corner's post is at v = wide
            } else if q.rails[0] && room(-deep, -1.0, -40.0, 0.0, 4.0) {
                turn = 2;
            }
        }
        let toe = l * 2.0 / (q.count() as f64 - 2.0);
        if turn > 0 {
            q.turn = turn;
        } else if room(-toe - 24.0, -1.0, 1.0, w - 1.0, 20.0) {
            q.toe = toe;
        }
    }

    // What stops a walker: every wall less its doorways, and what is over each doorway.
    pub(crate) fn add_solid(&mut self) {
        for i in 0..self.walls.len() {
            let w = self.walls[i];
            let mut pieces: Vec<(f64, f64)> = Vec::new();
            pieces.push(if w.along_i { (w.b.a0, w.b.a1) } else { (w.b.f0, w.b.f1) });
            for n in 0..self.cuts.len() {
                let c = self.cuts[n];
                let (q0, q1) = if w.along_i { (w.b.f0, w.b.f1) } else { (w.b.a0, w.b.a1) };
                if c.door && c.floor == w.floor && c.along_i == w.along_i && c.t1.min(q1) - c.t0.max(q0) > 0.5 {
                    minus(&mut pieces, c.lo, c.hi);
                }
            }
            if self.holes.len() > 0 {
                let list = self.hollows(i);
                for n in 0..list.len() {
                    minus(&mut pieces, list[n].0, list[n].1);
                    self.add_hollow(i, list[n].0, list[n].1, &list[n].2);
                }
            }
            for n in 0..pieces.len() {
                let (lo, hi) = pieces[n];
                let b = if w.along_i { Block::new(lo, hi, w.b.f0, w.b.f1, w.b.z0, w.b.z1) } else { Block::new(w.b.a0, w.b.a1, lo, hi, w.b.z0, w.b.z1) };
                self.solid.push(b);
            }
        }
        for n in 0..self.cuts.len() {
            let c = self.cuts[n];
            if !c.door {
                continue;
            }
            let z1 = self.wall_z1(c.floor);
            let b = if c.along_i { Block::new(c.lo, c.hi, c.t0, c.t1, c.z1, z1) } else { Block::new(c.t0, c.t1, c.lo, c.hi, c.z1, z1) };
            self.solid.push(b);
            // under the doorway of the ground floor the wall goes on into the ground
            if c.floor == 0 {
                let b = if c.along_i { Block::new(c.lo, c.hi, c.t0, c.t1, self.floor_y, c.z0) } else { Block::new(c.t0, c.t1, c.lo, c.hi, self.floor_y, c.z0) };
                self.solid.push(b);
            }
        }
    }

    // Is there room for a door leaf lying along the wall face `v` (towards `dir`) from u0 to u1?
    fn face_free(&self, c: &Cut, v: f64, dir: f64, u0: f64, u1: f64) -> bool {
        let lo = if c.along_i { self.a0 + OUTER_T } else { self.f0 + OUTER_T };
        let hi = if c.along_i { self.a1 - OUTER_T } else { self.f1 - OUTER_T };
        if u0 < lo || u1 > hi {
            return false;
        }
        for k in 0..5 {
            let u = u0 + (u1 - u0) * (k as f64) / 4.0;
            let w = v + dir * 2.0;
            let (a, f) = if c.along_i { (u, w) } else { (w, u) };
            if self.wall_at(c.floor, a, f) {
                return false;
            }
        }
        for n in 0..self.cuts.len() {
            let o = self.cuts[n];
            if o.floor == c.floor && o.along_i == c.along_i && o.t1.min(c.t1) - o.t0.max(c.t0) > 0.5 && o.hi.min(u1) - o.lo.max(u0) > 0.5 {
                return false;
            }
        }
        true
    }

    // The face of a crossing wall just beside the jamb at `u` (on the side `side` of it) that reaches `len` into the room: the leaf
    // can lie along it.
    fn beside(&self, c: &Cut, v: f64, dir: f64, u: f64, side: f64, len: f64) -> Option<f64> {
        for i in 0..self.walls.len() {
            let w = self.walls[i];
            if w.floor != c.floor || w.along_i == c.along_i {
                continue;
            }
            let (p0, p1, q0, q1) = if c.along_i { (w.b.f0, w.b.f1, w.b.a0, w.b.a1) } else { (w.b.a0, w.b.a1, w.b.f0, w.b.f1) };
            let face = if side < 0.0 { q1 } else { q0 };
            let gap = (face - u) * side;
            let far = v + dir * len;
            if gap >= -0.01 && gap <= 8.0 && p0 <= v.min(far) + 1.0 && p1 >= v.max(far) - 1.0 {
                return Some(face);
            }
        }
        None
    }

    fn leaf_block(c: &Cut, u0: f64, u1: f64, v0: f64, v1: f64, z0: f64, z1: f64) -> Block {
        if c.along_i {
            Block::new(u0.min(u1), u0.max(u1), v0.min(v1), v0.max(v1), z0, z1)
        } else {
            Block::new(v0.min(v1), v0.max(v1), u0.min(u1), u0.max(u1), z0, z1)
        }
    }

    // Is a leaf standing free from the jamb clear of walls and stairs?
    fn leaf_clear(&self, c: &Cut, b: &Block) -> bool {
        let am = (b.a0 + b.a1) * 0.5;
        let fm = (b.f0 + b.f1) * 0.5;
        for k in 1..5 {
            let t = (k as f64) / 4.0;
            let (a, f) = if c.along_i { (am, b.f0 + (b.f1 - b.f0) * t) } else { (b.a0 + (b.a1 - b.a0) * t, fm) };
            if !self.inside_footprint(a, f) {
                return false;
            }
            for n in 0..self.stairs.len() {
                if self.stairs[n].floor == c.floor && (self.stairs[n].b.has(a, f) || self.stairs[n].corner().map_or(false, |q| q.has(a, f))) {
                    return false;
                }
            }
        }
        let (a, f) = if c.along_i { (am, (b.f0 + b.f1) * 0.5) } else { ((b.a0 + b.a1) * 0.5, fm) };
        !self.wall_at(c.floor, a, f)
    }

    // Is there a way past the end of a leaf that stands `dir` out into the room: neither the stair nor a wall within PAST of it?
    fn way_past(&self, c: &Cut, b: &Block, dir: f64) -> bool {
        const PAST: f64 = 40.0;
        let (a0, a1, f0, f1) = if c.along_i {
            if dir > 0.0 { (b.a0, b.a1, b.f1, b.f1 + PAST) } else { (b.a0, b.a1, b.f0 - PAST, b.f0) }
        } else if dir > 0.0 {
            (b.a1, b.a1 + PAST, b.f0, b.f1)
        } else {
            (b.a0 - PAST, b.a0, b.f0, b.f1)
        };
        for n in 0..self.stairs.len() {
            let s = self.stairs[n];
            // past its foot is past it too: a body beside the leaf is as wide as the way
            let (ga, gf) = if c.along_i { (PAST, 0.0) } else { (0.0, PAST) };
            if s.floor == c.floor && a0 - ga < s.b.a1 && s.b.a0 < a1 + ga && f0 - gf < s.b.f1 && s.b.f0 < f1 + gf {
                return false;
            }
        }
        for n in 0..self.walls.len() {
            let w = self.walls[n];
            if w.floor == c.floor && a0 < w.b.a1 && w.b.a0 < a1 && f0 < w.b.f1 && w.b.f0 < f1 {
                return false;
            }
        }
        true
    }

    // Does a leaf standing there keep a walker out of another doorway?
    fn before_door(&self, cut: usize, b: &Block) -> bool {
        const FRONT: f64 = 28.0; // a walker's width before the wall
        for n in 0..self.cuts.len() {
            let o = self.cuts[n];
            if n == cut || !o.door || o.floor != self.cuts[cut].floor {
                continue;
            }
            let z = if o.along_i { Block::new(o.lo, o.hi, o.t0 - FRONT, o.t1 + FRONT, o.z0, o.z1) } else { Block::new(o.t0 - FRONT, o.t1 + FRONT, o.lo, o.hi, o.z0, o.z1) };
            if b.a0 < z.a1 && z.a0 < b.a1 && b.f0 < z.f1 && z.f0 < b.f1 {
                return true;
            }
        }
        false
    }

    // Every door's leaf stands open where it is least in the way: flat against the wall it hangs in, or along a wall beside the jamb.
    // An outer door's leaf stands straight into the room where neither fits, and walkers go round it, but never before another doorway or so
    // that nobody gets past its end: a shallow house whose wide front door has no other place shows none. Where doors work
    // that is where a leaf goes when it is opened, and one between rooms may stand into a room too (nobody has to go round that one).
    fn add_leaves(&mut self, doors: &Doors) {
        for n in 0..self.cuts.len() {
            let c = self.cuts[n];
            if !c.door {
                continue;
            }
            if self.spec.civic == sites::HANGAR || barn::is(self.spec.civic) && c.front {
                // its leaves slide along the outside of the wall
                if doors.worked {
                    self.hang(doors, n, -1.0, 1.0, true, hole(&c), false);
                }
                continue;
            }
            let len = c.hi - c.lo - 2.0;
            let z0 = c.z0 + 0.5;
            let z1 = c.z1 - 1.0;
            let mut done = false;
            // an outer door swings in; an inner one either way
            let dirs: [f64; 2] = if c.side == 0 || c.side == 2 {
                [1.0, 1.0]
            } else if c.side == 1 || c.side == 3 {
                [-1.0, -1.0]
            } else {
                [1.0, -1.0]
            };
            let outer = c.side >= 0;
            for pass in 0..3 {
                // inner doors: flat, then beside; outer: beside, then free, then flat
                let way = if outer { if pass == 0 { 1 } else if pass == 1 { 2 } else { 0 } } else { pass };
                if done || (!outer && way == 2 && !doors.worked) {
                    continue;
                }
                for k in 0..4 {
                    if done {
                        break;
                    }
                    let dir = dirs[k / 2];
                    let side = if k % 2 == 0 { -1.0 } else { 1.0 }; // the jamb at lo, at hi
                    let jamb = if side < 0.0 { c.lo } else { c.hi };
                    let v = if dir > 0.0 { c.t1 } else { c.t0 };
                    let mut block = None;
                    let mut free = false;
                    if way == 0 {
                        let far = jamb + side * len;
                        if self.face_free(&c, v, dir, jamb.min(far), jamb.max(far)) {
                            block = Some(HouseWalk::leaf_block(&c, jamb, far, v + dir * 0.5, v + dir * 3.5, z0, z1));
                        }
                    } else if way == 1 {
                        if let Some(face) = self.beside(&c, v, dir, jamb, side, len) {
                            block = Some(HouseWalk::leaf_block(&c, face - side * 0.5, face - side * 3.5, v, v + dir * len, z0, z1));
                        }
                    } else {
                        let b = HouseWalk::leaf_block(&c, jamb, jamb + side * 3.0, v, v + dir * len, z0, z1);
                        if self.leaf_clear(&c, &b) {
                            block = Some(b);
                            free = true;
                        }
                    }
                    if let Some(b) = block {
                        if outer && (self.before_door(n, &b) || (free && !self.way_past(&c, &b, dir))) {
                            continue;
                        }
                        if doors.worked {
                            self.hang(doors, n, side, dir, way == 0, b, free && outer);
                            done = true;
                            continue;
                        }
                        self.leaves.push(WallRun { floor: c.floor, along_i: if way == 0 { c.along_i } else { !c.along_i }, b: b });
                        if free {
                            self.solid.push(b);
                        }
                        done = true;
                    }
                }
            }
            if doors.worked && !done {
                // nowhere to go: straight into the room, through whatever is there
                let v = if dirs[0] > 0.0 { c.t1 } else { c.t0 };
                let b = HouseWalk::leaf_block(&c, c.lo, c.lo + 3.0, v, v + dirs[0] * len, z0, z1);
                self.hang(doors, n, -1.0, dirs[0], false, b, false);
            }
        }
    }

    // Hangs a door that works in hole `cut`, as it was left.
    pub(crate) fn hang(&mut self, doors: &Doors, cut: usize, side: f64, dir: f64, flat: bool, rest: Block, in_way: bool) {
        let mut d = Door { cut: cut, side: side, dir: dir, flat: flat, rest: rest, in_way: in_way, open: false, hp: doors.full, barred: false, mends: 0, swing: 0.0, jolt: 0.0, lit: [false, false] };
        if let Some(i) = doors.find(&self.spec, self.doors.len()) {
            d.open = doors.list[i].open;
            d.hp = doors.list[i].hp;
            d.barred = doors.list[i].barred;
            d.mends = doors.list[i].mends;
            d.swing = if d.open { 1.0 } else { 0.0 };
        }
        self.doors.push(d);
    }

    // The floors: the ground floor whole, the one above less the stair holes.
    fn add_floors(&mut self) {
        let mut whole = vec![Block::new(self.a0, self.a1, self.f0, self.f1, self.floor_y, self.floor_z(0))];
        if let Some(w) = if self.buried { None } else { self.well } {
            whole = less_rect(&whole, &w);
        }
        self.floors.extend(whole);
        for k in 1..self.storeys {
            let mut rects: Vec<Block> = Vec::new();
            let (a0, a1, f0, f1) = self.foot(k);
            rects.push(Block::new(a0, a1, f0, f1, self.ceil_z(k - 1), self.floor_z(k)));
            for n in 0..self.stairs.len() {
                if self.stairs[n].floor + 1 != k {
                    continue;
                }
                rects = less_rect(&rects, &self.stairs[n].b);
            }
            for q in 0..rects.len() {
                self.floors.push(rects[q]);
            }
        }
        let top = crate::oldbase::ceiling(self, self.storeys - 1);
        let (a0, a1, f0, f1) = self.foot(self.storeys - 1);
        let mut lid = vec![Block::new(a0, a1, f0, f1, top, self.top() + 2.0)];
        if crate::church::is(self.spec.civic) {
            lid = less_rect(&lid, &crate::church::shaft(&self.spec)); // (its tower goes up through the ceiling)
        }
        if let Some(w) = if self.buried { self.well } else { None } {
            lid = less_rect(&lid, &w);
        }
        self.lids = lid.len();
        self.cover.extend(lid);
        for n in 0..self.stairs.len() {
            let list = self.stairs[n].boxes();
            self.cover.extend(list);
        }
    }

    // A rail round each stair hole, on every side but those where a wall stands, where the next flight up has its own down to the floor, and
    // where one steps onto a flight and off it.
    fn add_rails(&mut self) {
        for n in 0..self.stairs.len() {
            let s = self.stairs[n];
            let k = s.floor + 1;
            let z0 = self.floor_z(k);
            let z1 = z0 + RAIL_H;
            let (l, w) = (s.run(), s.wide());
            // the next flight starts at this hole's foot edge
            let next = self.stairs.iter().find(|o| o.floor == k && o.b.a0 < s.b.a1 && s.b.a0 < o.b.a1 && o.b.f0 < s.b.f1 && s.b.f0 < o.b.f1).copied();
            let back = s.half() || s.round();
            // edges: v = 0, the other side, the end, the foot
            // (a straight one's goes down to the floor; one that comes back is too high there for that)
            let skirt = next.map_or([false; 3], |o| if o.half() { [false; 3] } else { o.skirt });
            let mut runs: Vec<(f64, f64, f64, f64)> = Vec::new();
            if !skirt[0] {
                runs.push((0.0, l, -4.0, 0.0));
            }
            if !skirt[1] {
                runs.push((0.0, l, w, w + 4.0));
            }
            if back && !skirt[2] {
                runs.push((l, l + 4.0, -4.0, w + 4.0));
            }
            if !back && next.is_none() {
                runs.push((-4.0, 0.0, -4.0, w + 4.0));
            } else if s.half() {
                runs.push((-4.0, 0.0, next.map_or(-4.0, |o| o.lane), w - s.lane));
            } else if s.round() && next.is_none() {
                // over the foot there is floor again, as far as the post
                let (cu, cv, _) = s.hub();
                runs.push((cu - 4.0, cu, 0.0, cv - stairs::POST));
            }
            for (e, &(u0, u1, v0, v1)) in runs.iter().enumerate() {
                let b = s.block(u0, u1, v0, v1, z0, z1);
                let (am, fm) = ((b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
                let own = s.round() && e + 1 == runs.len() && next.is_none();
                if !own && (!self.inside_footprint(am, fm) || self.wall_at(k, am, fm)) {
                    continue;
                }
                self.rails.push(WallRun { floor: k, along_i: b.a1 - b.a0 > b.f1 - b.f0, b: b });
            }
        }
    }

    // The steps outside the outer doors, and the little roof over the front one (the closed house's, in the richer look).
    fn add_steps(&mut self, ctx: &Ctx) {
        let sill = self.floor_z(0);
        for n in 0..self.cuts.len() {
            let c = self.cuts[n];
            if !c.door || c.side < 0 {
                continue;
            }
            let face = if c.side == 0 { self.f0 } else if c.side == 1 { self.f1 } else if c.side == 2 { self.a0 } else { self.a1 };
            let mut s = DoorStep { side: c.side, mid: (c.lo + c.hi) * 0.5, half: (c.hi - c.lo) * 0.5, face: face, g: 0.0, n: 0 };
            let v = face + s.out() * 40.0;
            let (x, y) = if c.side < 2 { to_world(&self.spec, s.mid, v) } else { to_world(&self.spec, v, s.mid) };
            s.g = ctx.ground(x, y).min(sill);
            let drop = sill - s.g;
            let mut k = (drop / 9.0).ceil() as i32 - 1;
            k = k.max(0).min(8);
            s.n = k as usize;
            self.steps.push(s);
            if c.front && self.rich && !sites::of_sites(self.spec.civic) && self.spec.civic != worldgen::civic::FUEL && !barn::is(self.spec.civic) && !crate::lodge::is(self.spec.civic) && !crate::wharf::is(self.spec.civic) {
                let porch = s.slab(0.0, 40.0, 25.0, sill + 82.0, sill + 88.0);
                self.cover.push(porch);
            }
        }
    }

    // Pushes a walker (a disc of radius r at (x, y), feet at z) out of this house's walls, rails and the high part of its stairs.
    pub fn push(&self, x: &mut f64, y: &mut f64, r: f64, z: f64) -> bool {
        let dx = *x - self.cx;
        let dy = *y - self.cy;
        if dx * dx + dy * dy > (self.reach + r) * (self.reach + r) {
            return false;
        }
        let (mut a, mut f) = to_local(&self.spec, *x, *y);
        let mut moved = false;
        for i in 0..self.pieces.len() {
            let b = self.pieces[i];
            // furniture is never stepped onto, however low; walls come after it, so that a crowd is not pushed off a table into one
            if z + HEAD > b.z0 && z < b.z1 - 1.0 && push_rect(&mut a, &mut f, r, &b) {
                moved = true;
            }
        }
        for i in 0..self.solid.len() {
            let b = self.solid[i];
            if z + HEAD > b.z0 && z + STEP_UP < b.z1 && push_rect(&mut a, &mut f, r, &b) {
                moved = true;
            }
        }
        for i in 0..self.doors.len() {
            if let Some(b) = self.door_block(i) {
                if z + HEAD > b.z0 && z + STEP_UP < b.z1 && push_rect(&mut a, &mut f, r, &b) {
                    moved = true;
                }
            }
        }
        for i in 0..self.boards.len() {
            let b = self.boards[i].b;
            if self.boards[i].stops(z) && push_rect(&mut a, &mut f, r, &b) {
                moved = true;
            }
        }
        for i in 0..self.rails.len() {
            let b = self.rails[i].b;
            if z + HEAD > b.z0 && z + STEP_UP < b.z1 && push_rect(&mut a, &mut f, r, &b) {
                moved = true;
            }
        }
        if let Some(b) = self.pit() {
            // (who stands round an open trap door does not walk into it: he takes hold of the ladder)
            if z + HEAD > b.z1 && z < b.z1 + HEAD && push_rect(&mut a, &mut f, r, &b) {
                moved = true;
            }
        }
        for i in 0..self.edges.len() {
            let b = self.edges[i];
            if z + HEAD > b.z0 && z + STEP_UP < b.z1 && push_rect(&mut a, &mut f, r, &b) {
                moved = true;
            }
        }
        for i in 0..self.stairs.len() {
            let s = self.stairs[i];
            // solid where it is too high to step onto, from the side and from behind; one walks under a hung one, up the flight below it
            if s.push(&mut a, &mut f, r, z) {
                moved = true;
            }
        }
        if moved {
            let p = to_world(&self.spec, a, f);
            *x = p.0;
            *y = p.1;
        }
        moved
    }

    // The hole in the hut's floor, while its trap door is open.
    pub fn pit(&self) -> Option<Block> {
        if self.buried || self.lidded() { None } else { self.well }
    }

    // Is there a trap door in this house, and is it shut?
    pub fn lidded(&self) -> bool {
        self.well.is_some() && self.doors.iter().any(|d| self.cuts[d.cut].side == HATCH && !d.open && d.hp > 0.0)
    }

    // The highest floor, deck, stair or doorstep of this house at (x, y) that is not more than a step above z, and whether (x, y) is inside
    // the footprint.
    pub fn surface(&self, x: f64, y: f64, z: f64) -> Option<(f64, bool)> {
        let dx = x - self.cx;
        let dy = y - self.cy;
        if dx * dx + dy * dy > self.reach * self.reach {
            return None;
        }
        let (a, f) = to_local(&self.spec, x, y);
        let mut best: Option<f64> = None;
        let lim = z + STEP_UP;
        if let Some(w) = self.well {
            let over = w.has(a, f);
            if self.buried && z > self.top() && !over {
                return None; // on the hill
            }
            if !self.buried && over && w.z1 <= lim && self.pit().is_none() {
                best = Some(w.z1); // the trap door is shut
            }
        }
        for i in 0..self.floors.len() {
            let b = self.floors[i];
            if b.has(a, f) && b.z1 <= lim && (best.is_none() || b.z1 > best.unwrap_or(0.0)) {
                best = Some(b.z1);
            }
        }
        for i in 0..self.decks.len() {
            let b = self.decks[i];
            if b.has(a, f) && b.z1 <= lim && (best.is_none() || b.z1 > best.unwrap_or(0.0)) && !self.roofs.iter().any(|h| h.covers(a, f, 1.0)) {
                best = Some(b.z1);
            }
        }
        for i in 0..self.stairs.len() {
            if let Some(h) = self.stairs[i].surface(a, f, lim) {
                if best.is_none() || h > best.unwrap_or(0.0) {
                    best = Some(h);
                }
            }
        }
        for i in 0..self.steps.len() {
            if let Some(h) = self.steps[i].height(a, f, self.floor_z(0)) {
                if h <= lim && (best.is_none() || h > best.unwrap_or(0.0)) {
                    best = Some(h);
                }
            }
        }
        match best {
            Some(h) => Some((h, self.inside_footprint(a, f))),
            None => None,
        }
    }

    // As `enter`, for the outer doorways only, shut behind a figure that has gone well into the house (p is the point above it): the
    // camera may follow it through a door, but does not stay out looking in.
    pub fn enter_doors(&self, p: [f64; 3], q: [f64; 3]) -> f64 {
        let (pa, pf) = to_local(&self.spec, p[0], p[1]);
        if !self.inside_footprint(pa, pf) || p[2] <= self.spec.base || p[2] >= self.top() {
            return 1.0;
        }
        let (qa, qf) = to_local(&self.spec, q[0], q[1]);
        let mut best = 1.0f64;
        for n in 0..self.cuts.len() {
            let c = self.cuts[n];
            if !c.door || c.side < 0 {
                continue;
            }
            let depth = if c.side == 0 {
                pf - c.t1
            } else if c.side == 1 {
                c.t0 - pf
            } else if c.side == 2 {
                pa - c.t1
            } else {
                c.t0 - pa
            };
            if depth < FOLLOW_IN {
                continue;
            }
            let b = if c.along_i { Block::new(c.lo, c.hi, c.t0, c.t1, c.z0, c.z1) } else { Block::new(c.t0, c.t1, c.lo, c.hi, c.z0, c.z1) };
            let t = enter_box([pa, pf, p[2]], [qa, qf, q[2]], &b, 0.5);
            if t > 0.0 {
                best = best.min(t);
            }
        }
        best
    }

    // What the camera keeps clear of, walls, floors, the ceiling and what stands out of the walls, furniture, doors: those that reach into
    // the box from lo to hi (a, f, height), or miss it by a hair.
    fn seen_near(&self, lo: [f64; 3], hi: [f64; 3], out: &mut Vec<Block>) {
        const HAIR: f64 = 0.01;
        let meets = |b: &Block, more: f64| {
            b.a1 + more > lo[0] && b.a0 - more < hi[0] && b.f1 + more > lo[1] && b.f0 - more < hi[1] && b.z1 + HAIR > lo[2] && b.z0 - HAIR < hi[2]
        };
        for list in [&self.solid, &self.floors, &self.cover, &self.pieces] {
            for b in list.iter() {
                if meets(b, HAIR) {
                    out.push(*b);
                }
            }
        }
        for b in self.trim.iter() {
            if meets(b, PAINT_GAP + HAIR) {
                out.push(Block::new(b.a0 - PAINT_GAP, b.a1 + PAINT_GAP, b.f0 - PAINT_GAP, b.f1 + PAINT_GAP, b.z0, b.z1));
            }
        }
        for i in 0..self.doors.len() {
            if let Some(b) = self.door_block(i) {
                if meets(&b, HAIR) {
                    out.push(b);
                }
            }
        }
        for q in self.boards.iter() {
            if q.lens && meets(&q.b, HAIR) {
                out.push(q.b);
            }
        }
    }

    // Moves the point the camera looks from (x, y, height) sideways until nothing upright is within `room` of it: a body stands nearer
    // to a window sill than the camera may.
    pub fn stand_off(&self, p: &mut [f64; 3], room: f64) {
        let (dx, dy) = (p[0] - self.cx, p[1] - self.cy);
        if dx * dx + dy * dy > (self.reach + room) * (self.reach + room) {
            return;
        }
        let (mut a, mut f) = to_local(&self.spec, p[0], p[1]);
        let mut moved = false;
        let mut near: Vec<Block> = Vec::new();
        self.seen_near([-FAR, -FAR, p[2] - room], [FAR, FAR, p[2] + room], &mut near);
        for _turn in 0..3 {
            let mut still = true;
            for b in near.iter() {
                // (a little way into the room kept before a sill is out of it again; deep in a thing it stays)
                let deep = b.has(a - 2.0, f) && b.has(a + 2.0, f) && b.has(a, f - 2.0) && b.has(a, f + 2.0);
                if p[2] > b.z0 - room && p[2] < b.z1 + room && !deep && push_rect(&mut a, &mut f, room, b) {
                    still = false;
                }
            }
            if still {
                break;
            }
            moved = true;
        }
        if moved {
            let (x, y) = to_world(&self.spec, a, f);
            p[0] = x;
            p[1] = y;
        }
    }

    // How far the camera may go from p towards q (x, y, height) before it comes within `grow` of a wall, floor, ceiling, door or piece
    // of furniture: a fraction of the way, 1 if nothing is there.
    pub fn enter(&self, p: [f64; 3], q: [f64; 3], grow: f64, way: &mut Way) {
        let dx = p[0] - self.cx;
        let dy = p[1] - self.cy;
        let len = (q[0] - p[0]).abs() + (q[1] - p[1]).abs();
        if dx * dx + dy * dy > (self.reach + len + grow) * (self.reach + len + grow) {
            return;
        }
        let (pa, pf) = to_local(&self.spec, p[0], p[1]);
        let (qa, qf) = to_local(&self.spec, q[0], q[1]);
        let from = [pa, pf, p[2]];
        let to = [qa, qf, q[2]];
        let mut near: Vec<Block> = Vec::new();
        let (mut lo, mut hi) = (from, to);
        for k in 0..3 {
            lo[k] = from[k].min(to[k]) - grow;
            hi[k] = from[k].max(to[k]) + grow;
        }
        self.seen_near(lo, hi, &mut near);
        for b in near.iter() {
            let b = *b;
            // (the top ceiling, or a flat roof, where it has a hole)
            if !self.roofs.is_empty() && b.z0 >= self.ceil_z(self.storeys - 1) - 0.01 && self.through_roof(from, to, &b) {
                continue;
            }
            let t = enter_box(from, to, &b, grow);
            if t > 1.0 {
                continue;
            }
            let gap = box_gap(from, &b);
            if gap < grow + BESIDE {
                // Beside the figure already, as a sill is when one leans on the wall. The way may lead past it, if it does not touch it;
                // it only must not end there.
                let touch = enter_box(from, to, &b, (gap - 0.05).max(0.0).min(TOUCH));
                if touch > 0.0 {
                    way.free = way.free.min(touch);
                }
                way.past.push((t, leave_box(from, to, &b, grow)));
            } else {
                way.free = way.free.min(t);
            }
            let t = if t > 0.0 { t } else { enter_box(from, to, &b, (gap - 0.05).max(0.5).min(grow)) };
            if t > 0.0 {
                way.tight = way.tight.min(t);
            }
        }
    }

    // Where a line of sight from p to q (world game units: x, y, height) is stopped by the house, as a fraction of the way; 1.0 if
    // nothing of it is in the way. Walls stop it except through their doorways and window holes; floors and the top ceiling stop it
    // too, and so do shut doors. Furniture, rails, stairs and open door leaves do not.
    pub fn sight(&self, p: [f64; 3], q: [f64; 3]) -> f64 {
        let mut best = self.sight_walls(p, q);
        if (self.doors.is_empty() && self.boards.is_empty()) || (best >= 1.0 && !self.crosses(p, q)) {
            return best;
        }
        let (pa, pf) = to_local(&self.spec, p[0], p[1]);
        let (qa, qf) = to_local(&self.spec, q[0], q[1]);
        for n in 0..self.doors.len() {
            if let Some(b) = self.shut_block(n) {
                best = best.min(enter_box([pa, pf, p[2]], [qa, qf, q[2]], &b, 0.0));
            }
        }
        for n in 0..self.boards.len() {
            if self.boards[n].sight {
                best = best.min(enter_box([pa, pf, p[2]], [qa, qf, q[2]], &self.boards[n].b, 0.0));
            }
        }
        best
    }

    // Where the line from p to q runs into what sight() looks past, and a thing held out does not: furniture, treads, frames and sills, door
    // leaves however they stand, and every board. A fraction of the way; 1.0 if there is nothing. What p itself is in does not count.
    pub fn things_way(&self, p: [f64; 3], q: [f64; 3]) -> f64 {
        if !self.crosses(p, q) {
            return 1.0;
        }
        let (pa, pf) = to_local(&self.spec, p[0], p[1]);
        let (qa, qf) = to_local(&self.spec, q[0], q[1]);
        let (from, to) = ([pa, pf, p[2]], [qa, qf, q[2]]);
        let meet = |best: f64, b: &Block| {
            let t = enter_box(from, to, b, 0.0);
            if t > 0.0 { best.min(t) } else { best }
        };
        let mut best = 1.0f64;
        for list in [&self.pieces, &self.trim] {
            best = list.iter().fold(best, meet);
        }
        best = self.cover.iter().skip(self.lids).fold(best, meet);
        for i in 0..self.doors.len() {
            if let Some(b) = self.door_block(i) {
                best = meet(best, &b);
            }
        }
        for o in self.boards.iter() {
            best = meet(best, &o.b);
        }
        best
    }

    // May the line from p to q touch this house at all?
    fn crosses(&self, p: [f64; 3], q: [f64; 3]) -> bool {
        let dx = p[0] - self.cx;
        let dy = p[1] - self.cy;
        let len = (q[0] - p[0]).abs() + (q[1] - p[1]).abs();
        dx * dx + dy * dy <= (self.reach + len) * (self.reach + len)
    }

    // The same as if every door stood open: what a way through the house is found by.
    pub fn sight_walls(&self, p: [f64; 3], q: [f64; 3]) -> f64 {
        let dx = p[0] - self.cx;
        let dy = p[1] - self.cy;
        let len = (q[0] - p[0]).abs() + (q[1] - p[1]).abs();
        if dx * dx + dy * dy > (self.reach + len) * (self.reach + len) {
            return 1.0;
        }
        let (pa, pf) = to_local(&self.spec, p[0], p[1]);
        let (qa, qf) = to_local(&self.spec, q[0], q[1]);
        let from = [pa, pf, p[2]];
        let to = [qa, qf, q[2]];
        let mut best = 1.0f64;
        for i in 0..self.walls.len() {
            let w = self.walls[i];
            // in at ta, out at tb
            let ta = enter_box(from, to, &w.b, 0.0);
            if ta >= best {
                continue;
            }
            let tb = 1.0 - enter_box(to, from, &w.b, 0.0);
            let mut through = false;
            for n in 0..self.cuts.len() {
                let c = self.cuts[n];
                if c.floor != w.floor || c.along_i != w.along_i {
                    continue;
                }
                let (q0, q1) = if w.along_i { (w.b.f0, w.b.f1) } else { (w.b.a0, w.b.a1) };
                if c.t1.min(q1) - c.t0.max(q0) <= 0.5 {
                    continue;
                }
                // a hole lets the line through if it is inside the hole where it enters the wall and where it leaves it
                let k = if w.along_i { 0 } else { 1 };
                let mut inside = true;
                for t in [ta, tb] {
                    let u = from[k] + (to[k] - from[k]) * t;
                    let z = from[2] + (to[2] - from[2]) * t;
                    if u < c.lo || u > c.hi || z < c.z0 || z > c.z1 {
                        inside = false;
                    }
                }
                if inside {
                    through = true;
                    break;
                }
            }
            if !through && self.holes.len() > 0 {
                through = self.through_holes(i, from, to, ta, tb.max(ta));
            }
            if !through {
                best = ta;
            }
        }
        let floors = self.floors.len();
        let top = self.lids.min(self.cover.len()); // (the ceiling; the rest of `cover` does not count)
        for p in self.partitions.iter() {
            best = best.min(enter_box(from, to, p, 0.0));
        }
        for i in 0..floors + top {
            let b = if i < floors { self.floors[i] } else { self.cover[i - floors] };
            if i < floors || !self.through_roof(from, to, &b) {
                best = best.min(enter_box(from, to, &b, 0.0));
            }
        }
        for i in 0..self.decks.len() {
            if !self.through_roof(from, to, &self.decks[i]) {
                best = best.min(enter_box(from, to, &self.decks[i], 0.0));
            }
        }
        best
    }

    // Does the line from `from` to `to` (a, f, height) pass this flat part of the roof, or the ceiling under it, through a hole in it?
    fn through_roof(&self, from: [f64; 3], to: [f64; 3], b: &Block) -> bool {
        if self.roofs.is_empty() || (to[2] - from[2]).abs() < 1.0e-9 {
            return false;
        }
        let t = ((b.z0 + b.z1) * 0.5 - from[2]) / (to[2] - from[2]);
        if t <= 0.0 || t >= 1.0 {
            return false;
        }
        let (a, f) = (from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t);
        // (the ceiling's hole is the smaller: roofs.rs)
        let part = if b.z0 < self.top() { 0.85 } else { 1.0 };
        self.roofs.iter().any(|h| h.covers(a, f, part))
    }
}
