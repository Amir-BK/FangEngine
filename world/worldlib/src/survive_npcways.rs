// survive_npcways - the way of an NPC to where it wants to go: round what stands about, through doors, up stairs; how far it could walk each way; and what it
// could stand behind (docs/design/npcs.md, "Ways and cover"). Outdoors the way is searched in squares round the walker and the goal, and pulled straight; in and
// out of houses one walks into, and inside them, it goes as the zombies do (survive_foes.rs, `route`), with a cache of its own. Owner: the NPC slice.

use fang::math::{cos, sin, TWO_PI};
use survival::npcio::{COVER, ROOM, WAYS};

use crate::character::BODY_RADIUS;
use crate::doorways::{in_door, stands_in};
use crate::housewalk::{to_local, to_world, Block, Cut, HouseWalk, HEAD, STEP_UP};
use crate::obstacle::{Obstacle, KIND_BLOCK, KIND_CAMP, KIND_BOX, KIND_CAR, KIND_FENCE, KIND_ROCK, KIND_STAND, KIND_TRUNK};
use crate::survive::{EventKind, Survival, BY_ANOTHER, SHUT_BY_ANOTHER};
use crate::survive_collapse::FLEES_IT;
use crate::survive_foes::{house_at, route, Graph, Wits};
use crate::survive_npcs::{Npc, Spot, STEP};
use crate::survive_rooms::Rooms;
use crate::town::HouseSpec;
use crate::world::World;

pub const THERE: f64 = 26.0; // so near a place it has got there

// Who crouches behind something has the chest and the head so high over the feet; who stands looks from STANDING; and a step to one side is SIDE_STEP.
pub const COVER_CHEST: f64 = 30.0;
pub const COVER_HEAD: f64 = 43.0;
pub const STANDING: f64 = 54.0;
pub const SIDE_STEP: f64 = 40.0;

const CELL: f64 = 24.0; // the squares of a search,
const MOST: i32 = 96;   // so many along a side at most,
const MARGIN: f64 = 360.0; // and so far round walker and goal
const SEARCH: u32 = 5000; // squares looked at in one search at most
const GROWN: f64 = 13.0; // what stands about is grown by this for the squares,
const CLEAR: f64 = 11.0; // by this for a straight line (the body is 12: it slides along what it grazes),
const ROOMY: f64 = 12.5; // and by this for the room each way
const WADED: f64 = 40.0; // nobody walks into deeper water
const PASSED: f64 = 18.0; // so near a corner of the way it goes on to the next
const AGAIN: f64 = 0.5; // seconds between two plans,
const AGAIN_IN: f64 = 0.099; // and in a house, where only the next point is known
const DOOR_WAIT: f64 = 0.4;
const DOOR_TOUCH: f64 = 12.0;
const HEADWAY: f64 = 1.0; // seconds in which one has to have got on,
const ASIDE_FOR: f64 = 0.4; // else one steps aside so long;
const TRIES: u8 = 5; // and after so many times in a row there is no way
const LOST_FOR: f64 = 4.0; // seconds until one without a way tries again
const AT_DOOR: f64 = 22.0; // the points before and behind an outer doorway, from the wall
const FORGET: u32 = 300; // steps after which the graphs of the houses are made anew (walls get broken)
const OPEN: usize = 64; // the buckets of a search: more than one step can add to what is left

// The squares round one: across, down, and what the step costs.
const ROUND: [(i32, i32, u32); 8] = [(1, 0, 10), (-1, 0, 10), (0, 1, 10), (0, -1, 10), (1, 1, 14), (1, -1, 14), (-1, 1, 14), (-1, -1, 14)];
// Cells of a search.
const UNKNOWN: u8 = 0;
const FREE: u8 = 1;
const WALL: u8 = 2;
const DONE: u8 = 3;

// The way of one of them, kept from step to step.
pub struct Going {
    pub goal: Option<Spot>,
    pub next: [f64; 2], // the point it can walk straight to
    pub left: f64,      // how far it still is, along the way
    pub there: bool,
    pub lost: bool,    // there is no way
    pub indoors: bool, // it is in a house
    path: Vec<[f64; 2]>, // the corners of the way,
    at: usize,           // the one it walks to,
    tail: f64,           // and how far it is beyond the last
    goal_at: [f64; 3],   // where the goal was when the way was begun
    age: f64,            // seconds since the last plan
    through: Option<[f64; 2]>, // the far side of the doorway it is going through
    mark: [f64; 2],      // where it was,
    mark_t: f64,         // so long ago
    stuck: u8,           // times in a row it has got nowhere
    aside: f64,          // seconds it still steps aside
    door: f64,           // seconds it has stood before a shut door
    wait: f64,           // seconds until one who has no way tries again
}

impl Going {
    pub fn new() -> Going {
        Going { goal: None, next: [0.0, 0.0], left: 0.0, there: false, lost: false, indoors: false, path: Vec::new(), at: 0, tail: 0.0, goal_at: [0.0; 3], age: 1.0e6, through: None, mark: [0.0, 0.0], mark_t: 0.0, stuck: 0, aside: 0.0, door: 0.0, wait: 0.0 }
    }

    pub fn stop(&mut self) {
        self.goal = None;
        self.there = false;
        self.lost = false;
    }

    pub fn go_to(&mut self, spot: Spot) {
        if self.goal != Some(spot) {
            self.goal = Some(spot);
            self.there = false;
            self.lost = false;
        }
    }

    // What is planned is thrown away: the next step plans anew.
    fn forget(&mut self) {
        self.path.clear();
        self.at = 0;
        self.tail = 0.0;
        self.through = None;
        self.age = 1.0e6;
    }

    fn give_up(&mut self) {
        self.forget();
        self.lost = true;
        self.wait = LOST_FOR;
        self.stuck = 0;
        self.aside = 0.0;
    }
}

// What the searches work in, for all of them.
pub struct Ways {
    pub plans: u32, // ways searched outdoors, ever,
    pub legs: u32,  // next points asked for in houses,
    pub looked: u32, // and squares looked at
    walls: Vec<Obstacle>,
    pub(crate) hot: Vec<Obstacle>, // what burns (survive_blaze.rs): nobody walks into it
    houses: Vec<(usize, usize)>,
    spare: Vec<Obstacle>,
    cells: Vec<u8>,
    cost: Vec<u32>,
    back: Vec<u8>, // of a square: the step that led to it
    open: Vec<Vec<u32>>,
    graphs: Vec<Graph>,
    graph_tick: u32,
    forgot: u32,
    rooms: Rooms,
}

impl Ways {
    pub fn new() -> Ways {
        Ways { plans: 0, legs: 0, looked: 0, walls: Vec::new(), hot: Vec::new(), houses: Vec::new(), spare: Vec::new(), cells: Vec::new(), cost: Vec::new(), back: Vec::new(), open: Vec::new(), graphs: Vec::new(), graph_tick: 0, forgot: 0, rooms: Rooms::new() }
    }
}

fn flat(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
}

fn xy(p: [f64; 3]) -> [f64; 2] {
    [p[0], p[1]]
}

fn chunk(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

// ---- what stands about ----------------------------------------------------------------------------------------------------

// A block of an open house as an obstacle in the world.
fn part(h: &HouseWalk, b: &Block) -> Obstacle {
    let mut o = Obstacle::new(KIND_FENCE);
    let (a, f) = ((b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
    let c = to_world(&h.spec, a, f);
    let e = to_world(&h.spec, a + 1.0, f);
    o.x = c.0;
    o.y = c.1;
    o.ux = e.0 - c.0;
    o.uy = e.1 - c.1;
    o.hu = (b.a1 - b.a0) * 0.5;
    o.hv = (b.f1 - b.f0) * 0.5;
    o.z0 = b.z0;
    o.top = b.z1;
    o
}

fn juts(h: &HouseWalk, b: &Block) -> bool {
    b.a0 < h.a0 - 2.0 || b.a1 > h.a1 + 2.0 || b.f0 < h.f0 - 2.0 || b.f1 > h.f1 + 2.0
}

// What stops a walker with the feet at z in the rectangle from `lo` to `hi`. `walls`: an open house is its walls and furniture (as World::collide_solid has it);
// else it is one box, with what stands out of it: the way through it is `route`'s business.
fn gather(world: &World, lo: [f64; 2], hi: [f64; 2], z: f64, walls: bool, houses: &mut Vec<(usize, usize)>, out: &mut Vec<Obstacle>) {
    out.clear();
    let m = 130.0;
    for cy in chunk(lo[1] - m)..(chunk(hi[1] + m) + 1) {
        for cx in chunk(lo[0] - m)..(chunk(hi[0] + m) + 1) {
            let i = match world.get(cx, cy) {
                Some(i) => i,
                None => continue,
            };
            for o in world.slots[i].obs.iter() {
                let r = if o.is_box() { o.hu + o.hv } else { o.hu };
                if o.x + r < lo[0] || o.x - r > hi[0] || o.y + r < lo[1] || o.y - r > hi[1] {
                    continue;
                }
                // (a roof top's things; and in one look round, what is under the feet)
                if o.rooftop && z < o.z0 || walls && (!o.blocks_at(z) || o.house && z + STEP_UP < o.top && world.opened(o)) {
                    continue;
                }
                // (a house is listed in every chunk it reaches into)
                if o.house && out.iter().any(|b| b.x == o.x && b.y == o.y && b.hu == o.hu && b.hv == o.hv) {
                    continue;
                }
                out.push(*o);
            }
        }
    }
    let (mx, my) = ((lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5);
    let half = ((hi[0] - lo[0]).max(hi[1] - lo[1])) * 0.5;
    if world.blocks.any() || world.blocks.camp.len() > 0 {
        world.blocks.obstacles(mx, my, half * 1.5, out);
        out.retain(|o| o.kind != KIND_BLOCK && o.kind != KIND_CAMP || o.z0 < z + HEAD && o.top > z + STEP_UP);
    }
    if world.logs.any() {
        // (a felled tree is clambered over; only where it is a wall is it gone round: logwalk.rs)
        world.logs.ways(world, mx, my, half * 1.5, z, out);
    }
    world.open_houses_near(mx, my, half, houses);
    for k in 0..houses.len() {
        let h = &world.slots[houses[k].0].open[houses[k].1];
        if !walls {
            for b in h.solid.iter() {
                if juts(h, b) && z + HEAD > b.z0 && z + STEP_UP < b.z1 {
                    out.push(part(h, b));
                }
            }
            continue;
        }
        for b in h.pieces.iter() {
            if z + HEAD > b.z0 && z < b.z1 - 1.0 {
                out.push(part(h, b));
            }
        }
        for b in h.solid.iter().chain(h.edges.iter()).chain(h.rails.iter().map(|r| &r.b)) {
            if z + HEAD > b.z0 && z + STEP_UP < b.z1 {
                out.push(part(h, b));
            }
        }
        for n in 0..h.doors.len() {
            if let Some(b) = h.door_block(n) {
                if z + HEAD > b.z0 && z + STEP_UP < b.z1 {
                    out.push(part(h, &b));
                }
            }
        }
        for b in h.boards.iter() {
            if b.stops(z) {
                out.push(part(h, &b.b));
            }
        }
        // (a flight is walked up from its foot; to one who only looks round it is in the way)
        for s in h.stairs.iter() {
            if s.b.z1 > z + STEP_UP && s.b.z0 < z + HEAD {
                out.push(part(h, &s.b));
            }
        }
    }
}

// Is (x, y) within r of the obstacle's footprint (a box with square corners)?
fn holds(o: &Obstacle, p: [f64; 2], r: f64) -> bool {
    let (dx, dy) = (p[0] - o.x, p[1] - o.y);
    if o.is_box() {
        (dx * o.ux + dy * o.uy).abs() < o.hu + r && (dy * o.ux - dx * o.uy).abs() < o.hv + r
    } else {
        dx * dx + dy * dy < (o.hu + r) * (o.hu + r)
    }
}

// Does the stretch from p to q come within r of the obstacle? (Not of one that p is at already: the walker slides off that.)
fn crosses(o: &Obstacle, p: [f64; 2], q: [f64; 2], r: f64) -> bool {
    let far = if o.is_box() { o.hu + o.hv } else { o.hu } + r;
    if o.x + far < p[0].min(q[0]) || o.x - far > p[0].max(q[0]) || o.y + far < p[1].min(q[1]) || o.y - far > p[1].max(q[1]) || holds(o, p, r) {
        return false;
    }
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let (px, py) = (p[0] - o.x, p[1] - o.y);
    if !o.is_box() {
        let t = (-(px * dx + py * dy) / (dx * dx + dy * dy).max(1.0e-9)).max(0.0).min(1.0);
        let (ex, ey) = (px + dx * t, py + dy * t);
        return ex * ex + ey * ey < (o.hu + r) * (o.hu + r);
    }
    let from = [px * o.ux + py * o.uy, py * o.ux - px * o.uy];
    let go = [dx * o.ux + dy * o.uy, dy * o.ux - dx * o.uy];
    let half = [o.hu + r, o.hv + r];
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    for k in 0..2 {
        if go[k].abs() < 1.0e-9 {
            if from[k].abs() >= half[k] {
                return false;
            }
            continue;
        }
        let u = (-half[k] - from[k]) / go[k];
        let v = (half[k] - from[k]) / go[k];
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
    }
    t0 < t1
}

// How far from p along the unit vector d one comes within r of the obstacle, if that is nearer than `best`.
fn ray(o: &Obstacle, p: [f64; 2], d: [f64; 2], r: f64, best: f64) -> f64 {
    const ALONG: f64 = 0.08; // so much inwards is still along it: one slides
    let (px, py) = (p[0] - o.x, p[1] - o.y);
    let far = if o.is_box() { o.hu + o.hv } else { o.hu } + r;
    let ahead = -(px * d[0] + py * d[1]);
    if ahead + far <= 0.0 || ahead - far >= best || (px * d[1] - py * d[0]).abs() >= far {
        return best;
    }
    if !o.is_box() {
        let need = o.hu + r;
        let c = px * px + py * py - need * need;
        if c <= 0.0 {
            return if -ahead > -ALONG * need { best } else { 0.0 };
        }
        let disc = ahead * ahead - c;
        if ahead <= 0.0 || disc <= 0.0 {
            return best;
        }
        return best.min(ahead - disc.sqrt());
    }
    let from = [px * o.ux + py * o.uy, py * o.ux - px * o.uy];
    let go = [d[0] * o.ux + d[1] * o.uy, d[1] * o.ux - d[0] * o.uy];
    let core = [o.hu, o.hv];
    let half = [o.hu + r, o.hv + r];
    if from[0].abs() < half[0] && from[1].abs() < half[1] {
        let e = [from[0] - from[0].max(-core[0]).min(core[0]), from[1] - from[1].max(-core[1]).min(core[1])];
        let long = (e[0] * e[0] + e[1] * e[1]).sqrt();
        return if long > 0.0 && e[0] * go[0] + e[1] * go[1] > -ALONG * long { best } else { 0.0 };
    }
    let mut t0 = 0.0f64;
    let mut t1 = best;
    for k in 0..2 {
        if go[k].abs() < 1.0e-9 {
            if from[k].abs() >= half[k] {
                return best;
            }
            continue;
        }
        let u = (-half[k] - from[k]) / go[k];
        let v = (half[k] - from[k]) / go[k];
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
    }
    if t0 < t1 { t0 } else { best }
}

// Can one walk straight from p to q: nothing in the way, and (for who does not swim already) no deep water?
fn line_free(world: &World, walls: &Vec<Obstacle>, p: [f64; 2], q: [f64; 2], swims: bool) -> bool {
    for o in walls.iter() {
        if crosses(o, p, q, CLEAR) {
            return false;
        }
    }
    if !swims {
        let n = (flat(p, q) / CELL).ceil().max(1.0) as i32;
        for k in 1..(n + 1) {
            let t = (k as f64) / (n as f64);
            if world.water_over(p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t) > WADED {
                return false;
            }
        }
    }
    true
}

// ---- the search outdoors --------------------------------------------------------------------------------------------------

// The squares of one search.
struct Field {
    x0: f64,
    y0: f64,
    w: i32,
    h: i32,
    swims: bool,
    wet: bool, // some square of it is too deep
}

impl Field {
    fn middle(&self, c: (i32, i32)) -> [f64; 2] {
        [self.x0 + ((c.0 as f64) + 0.5) * CELL, self.y0 + ((c.1 as f64) + 0.5) * CELL]
    }

    fn cell(&self, p: [f64; 2]) -> (i32, i32) {
        ((((p[0] - self.x0) / CELL).floor() as i32).max(0).min(self.w - 1), (((p[1] - self.y0) / CELL).floor() as i32).max(0).min(self.h - 1))
    }

    fn index(&self, c: (i32, i32)) -> usize {
        (c.1 * self.w + c.0) as usize
    }

    // May one be in this square? The water is asked for the first time somebody comes to it.
    fn free(&mut self, world: &World, cells: &mut Vec<u8>, c: (i32, i32)) -> bool {
        if c.0 < 0 || c.1 < 0 || c.0 >= self.w || c.1 >= self.h {
            return false;
        }
        let i = self.index(c);
        if cells[i] == UNKNOWN {
            let p = self.middle(c);
            let deep = !self.swims && world.water_over(p[0], p[1]) > WADED;
            self.wet = self.wet || deep;
            cells[i] = if deep { WALL } else { FREE };
        }
        cells[i] != WALL
    }
}

// How far two squares are apart at least, in the costs of ROUND.
fn guess(a: (i32, i32), b: (i32, i32)) -> u32 {
    let (dx, dy) = ((a.0 - b.0).abs() as u32, (a.1 - b.1).abs() as u32);
    10 * dx.max(dy) + 4 * dx.min(dy)
}

impl Ways {
    // The way from p to `to` outdoors, into `path`; `left` of it is what lies beyond the last corner. False: there is none, not even towards it.
    // `wide`: the squares lie all round the walker, not along the line to the goal: the way out of a long yard may lead away from it.
    fn search(&mut self, world: &World, p: [f64; 3], to: [f64; 2], swims: bool, wide: bool, path: &mut Vec<[f64; 2]>, left: &mut f64) -> bool {
        self.plans = self.plans.wrapping_add(1);
        path.clear();
        *left = 0.0;
        let from = xy(p);
        // a goal too far off for the squares is made for half the way
        let long = flat(from, to);
        let half = (MOST as f64) * CELL * 0.5;
        let most = if wide { half - MARGIN } else { (MOST as f64) * CELL - 2.0 * MARGIN - CELL };
        let share = (most / long.max(1.0)).min(1.0);
        let aim = [from[0] + (to[0] - from[0]) * share, from[1] + (to[1] - from[1]) * share];
        let (low, high) = if wide {
            ([from[0] - half, from[1] - half], [from[0] + half, from[1] + half])
        } else {
            ([from[0].min(aim[0]) - MARGIN, from[1].min(aim[1]) - MARGIN], [from[0].max(aim[0]) + MARGIN, from[1].max(aim[1]) + MARGIN])
        };
        let x0 = (low[0] / CELL).floor() * CELL;
        let y0 = (low[1] / CELL).floor() * CELL;
        let w = (((high[0] - x0) / CELL).ceil() as i32).min(MOST);
        let h = (((high[1] - y0) / CELL).ceil() as i32).min(MOST);
        let mut field = Field { x0: x0, y0: y0, w: w, h: h, swims: swims, wet: false };
        let count = (w as usize) * (h as usize);
        self.cells.clear();
        self.cells.resize(count, UNKNOWN);
        self.cost.clear();
        self.cost.resize(count, u32::MAX);
        self.back.clear();
        self.back.resize(count, 0);
        while self.open.len() < OPEN {
            self.open.push(Vec::new());
        }
        for b in self.open.iter_mut() {
            b.clear();
        }
        gather(world, [x0, y0], [x0 + (w as f64) * CELL, y0 + (h as f64) * CELL], p[2], false, &mut self.houses, &mut self.walls);
        self.walls.extend_from_slice(&self.hot);
        // (what one is at already is slid off, not stood in)
        self.walls.retain(|o| !holds(o, from, CLEAR));
        for o in self.walls.iter() {
            let (ex, ey) = if o.is_box() { (o.ux.abs() * (o.hu + GROWN) + o.uy.abs() * (o.hv + GROWN), o.uy.abs() * (o.hu + GROWN) + o.ux.abs() * (o.hv + GROWN)) } else { (o.hu + GROWN, o.hu + GROWN) };
            let cx0 = (((o.x - ex - x0) / CELL - 0.5).ceil() as i32).max(0);
            let cx1 = (((o.x + ex - x0) / CELL - 0.5).floor() as i32).min(w - 1);
            let cy0 = (((o.y - ey - y0) / CELL - 0.5).ceil() as i32).max(0);
            let cy1 = (((o.y + ey - y0) / CELL - 0.5).floor() as i32).min(h - 1);
            for cy in cy0..(cy1 + 1) {
                for cx in cx0..(cx1 + 1) {
                    if holds(o, field.middle((cx, cy)), GROWN) {
                        self.cells[(cy * w + cx) as usize] = WALL;
                    }
                }
            }
        }
        // one who is hard against something may stand in a square that leads nowhere: then the search begins a little way off, where a straight line leads
        let mut start = field.cell(from);
        let mut exit: Option<[f64; 2]> = None;
        if self.cells[field.index(start)] == WALL {
            let mut near = 1.0e12;
            for far in [30.0, 48.0, 66.0] {
                for k in 0..WAYS {
                    let yaw = k as f32 * TWO_PI / WAYS as f32;
                    let q = [from[0] + cos(yaw) as f64 * far, from[1] + sin(yaw) as f64 * far];
                    let c = field.cell(q);
                    if flat(q, aim) < near && field.free(world, &mut self.cells, c) && line_free(world, &self.walls, from, q, swims) {
                        near = flat(q, aim);
                        exit = Some(q);
                    }
                }
                if let Some(q) = exit {
                    start = field.cell(q);
                    break;
                }
            }
        }
        self.cells[field.index(start)] = FREE;
        // where the goal's own square is not free, the nearest that is
        let mut goal = field.cell(aim);
        if !field.free(world, &mut self.cells, goal) {
            let mut near = 1.0e12;
            let want = goal;
            // (as far out as the middle of a house is from its walls)
            for r in 1..15 {
                for dy in -r..(r + 1) {
                    for dx in -r..(r + 1) {
                        let c = (want.0 + dx, want.1 + dy);
                        if field.free(world, &mut self.cells, c) && flat(field.middle(c), aim) < near {
                            near = flat(field.middle(c), aim);
                            goal = c;
                        }
                    }
                }
                if near < 1.0e12 {
                    break;
                }
            }
        }
        // the search: the squares by what the way through them costs at least
        let first = guess(start, goal);
        self.cost[field.index(start)] = 0;
        self.open[(first as usize) % OPEN].push(field.index(start) as u32);
        let mut waiting = 1;
        let mut level = first;
        let mut best = start;
        let mut nearest = first;
        let mut looked = 0;
        let mut edge = false; // it has come to where the squares end
        while waiting > 0 && looked < SEARCH {
            let i = match self.open[(level as usize) % OPEN].pop() {
                Some(i) => i as usize,
                None => {
                    level += 1;
                    continue;
                }
            };
            waiting -= 1;
            if self.cells[i] == DONE {
                continue;
            }
            self.cells[i] = DONE;
            looked += 1;
            let c = ((i as i32) % w, (i as i32) / w);
            edge = edge || c.0 == 0 || c.1 == 0 || c.0 == w - 1 || c.1 == h - 1;
            let to_go = guess(c, goal);
            if to_go < nearest {
                nearest = to_go;
                best = c;
            }
            if c == goal {
                break;
            }
            for k in 0..ROUND.len() {
                let (dx, dy, price) = ROUND[k];
                let n = (c.0 + dx, c.1 + dy);
                if !field.free(world, &mut self.cells, n) {
                    continue;
                }
                // (not between two corners)
                if dx != 0 && dy != 0 && (!field.free(world, &mut self.cells, (c.0 + dx, c.1)) || !field.free(world, &mut self.cells, (c.0, c.1 + dy))) {
                    continue;
                }
                let j = field.index(n);
                let cost = self.cost[i] + price;
                if self.cells[j] != DONE && cost < self.cost[j] {
                    self.cost[j] = cost;
                    self.back[j] = k as u8;
                    self.open[((cost + guess(n, goal)) as usize) % OPEN].push(j as u32);
                    waiting += 1;
                }
            }
        }
        self.looked = self.looked.wrapping_add(looked);
        // (all seen without the goal, but it goes on past the edge)
        if !wide && edge && waiting == 0 && best != goal {
            return self.search(world, p, to, swims, true, path, left);
        }
        // the squares of the way, from the far end back
        let mut trail: Vec<[f64; 2]> = Vec::new();
        let mut c = best;
        while c != start {
            trail.push(field.middle(c));
            let (dx, dy, _) = ROUND[self.back[field.index(c)] as usize];
            c = (c.0 - dx, c.1 - dy);
        }
        if let Some(q) = exit {
            trail.push(q);
        }
        trail.reverse();
        let whole = best == goal && share >= 1.0;
        if whole {
            trail.push(to);
        }
        if trail.is_empty() {
            // no way at all from here
            if nearest == 0 {
                path.push(to);
                return true;
            }
            return false;
        }
        // pulled straight: the farthest square there is a free line to, and from there on again; a few corners are enough
        let mut anchor = from;
        let mut i = 0;
        let dry = swims || !field.wet;
        while i < trail.len() && path.len() < 3 {
            // by strides that double while the line is free, then halve
            let mut j = i;
            let mut stride = 1;
            let mut grows = true;
            while stride > 0 {
                if j + stride < trail.len() && line_free(world, &self.walls, anchor, trail[j + stride], dry) {
                    j += stride;
                    stride = if grows { stride * 2 } else { stride / 2 };
                } else {
                    grows = false;
                    stride /= 2;
                }
            }
            anchor = trail[j];
            path.push(anchor);
            i = j + 1;
        }
        for k in i..trail.len() {
            *left += flat(anchor, trail[k]);
            anchor = trail[k];
        }
        *left += flat(anchor, to);
        true
    }
}

// ---- in and out of houses -------------------------------------------------------------------------------------------------

// Is (a, f) in the passage of a doorway, so that walking straight through is safe?
fn in_doorway(c: &Cut, a: f64, f: f64) -> bool {
    let (u, v) = if c.along_i { (a, f) } else { (f, a) };
    (u - (c.lo + c.hi) * 0.5).abs() < (c.hi - c.lo) * 0.5 - BODY_RADIUS && v > c.t0 - 30.0 && v < c.t1 + 30.0
}

// The points outside and inside an outer doorway, in the house's frame.
fn door_points(c: &Cut) -> ([f64; 2], [f64; 2]) {
    let mid = (c.lo + c.hi) * 0.5;
    let at = |v: f64| if c.along_i { [mid, v] } else { [v, mid] };
    if c.side == 0 || c.side == 2 {
        (at(c.t0 - AT_DOOR), at(c.t1 + AT_DOOR))
    } else {
        (at(c.t1 + AT_DOOR), at(c.t0 - AT_DOOR))
    }
}

// The outer doorway of house (slot, k) that makes the shortest way from p to q, of those that are not barred or boarded up: its points outside and inside, in
// the world, and whether p is in it. None: there is no such door.
fn door_of(world: &World, slot: usize, k: usize, p: [f64; 2], q: [f64; 2]) -> Option<([f64; 2], [f64; 2], bool)> {
    let h = &world.slots[slot].open[k];
    let here = to_local(&h.spec, p[0], p[1]);
    let mut best = 1.0e12;
    let mut found = None;
    for n in 0..h.passages() {
        let c = h.passage(n);
        if !c.door || c.side < 0 || c.floor != 0 || world.boarded(&h.spec, &c) {
            continue;
        }
        let shut = (0..h.doors.len()).any(|d| {
            let at = crate::doors::DoorAt { slot: slot, house: k, n: d };
            h.doors[d].cut == n && !h.doors[d].open && h.doors[d].hp > 0.0 && (world.door_barred(at) || world.beam_at(at).is_some())
        });
        if shut {
            continue;
        }
        let (out, into) = door_points(&c);
        let a = to_world(&h.spec, out[0], out[1]);
        let b = to_world(&h.spec, into[0], into[1]);
        let cost = flat(p, [a.0, a.1]).min(flat(p, [b.0, b.1])) + flat([a.0, a.1], q);
        if cost < best {
            best = cost;
            found = Some(([a.0, a.1], [b.0, b.1], in_doorway(&c, here.0, here.1)));
        }
    }
    found
}

impl Survival {
    // The next point inside house (slot, k) on the way from p to `to`, a point in it.
    fn npc_leg(&mut self, world: &World, p: [f64; 3], to: [f64; 3], house: (usize, usize)) -> [f64; 2] {
        let tick = self.npcs.tick;
        let w = &mut self.npcs.ways;
        w.legs = w.legs.wrapping_add(1);
        if tick.wrapping_sub(w.forgot) >= FORGET {
            w.forgot = tick;
            w.graphs.clear();
        }
        w.rooms.now = (tick as f64) * STEP;
        let wits = Wits { sills: false, pathed: true, rooms: &mut w.rooms, scratch: &mut w.spare };
        let next = route(&mut w.graphs, &mut w.graph_tick, world, p, to, BODY_RADIUS, Some(house), Some(wits));
        [next.0, next.1]
    }

    // Brings the way of n to its goal up to date.
    fn npc_plan(&mut self, world: &World, n: &mut Npc, to: [f64; 3], own: Option<(usize, usize)>, goal: Option<(usize, usize)>) {
        let p = n.place();
        let here = xy(p);
        let end = xy(to);
        n.going.age = 0.0;
        n.going.at = 0;
        if let Some(v) = n.going.through {
            if flat(here, v) >= PASSED * 0.7 {
                n.going.path.clear();
                n.going.path.push(v);
                n.going.tail = flat(v, end);
                return;
            }
            n.going.through = None;
        }
        let mut aim = end;
        let mut behind = 0.0; // of the way, beyond `aim`
        match own {
            Some(h) if goal == Some(h) => {
                let next = self.npc_leg(world, p, to, h);
                n.going.path.clear();
                n.going.path.push(next);
                n.going.tail = flat(next, end);
                return;
            }
            Some(h) => {
                // out of this one first
                let (out, into, in_it) = match door_of(world, h.0, h.1, here, end) {
                    Some(d) => d,
                    None => return n.going.give_up(),
                };
                n.going.path.clear();
                if in_it || flat(here, into) < 14.0 {
                    n.going.through = Some(out);
                    n.going.path.push(out);
                    n.going.tail = flat(out, end);
                } else {
                    let floor = world.slots[h.0].open[h.1].floor_z(0);
                    let next = self.npc_leg(world, p, [into[0], into[1], floor], h);
                    n.going.path.push(next);
                    n.going.tail = flat(next, into) + flat(into, out) + flat(out, end);
                }
                return;
            }
            None => {
                if let Some(h) = goal {
                    let (out, into, in_it) = match door_of(world, h.0, h.1, here, end) {
                        Some(d) => d,
                        None => return n.going.give_up(),
                    };
                    if in_it || flat(here, out) < 16.0 {
                        n.going.through = Some(into);
                        n.going.path.clear();
                        n.going.path.push(into);
                        n.going.tail = flat(into, end);
                        return;
                    }
                    aim = out;
                    behind = flat(out, into) + flat(into, end);
                }
            }
        }
        let swims = n.swims();
        let mut tail = 0.0;
        if self.npcs.ways.search(world, p, aim, swims, false, &mut n.going.path, &mut tail) {
            n.going.tail = tail + behind;
            // (at the end of all there is, and not there)
            if n.going.path.len() == 1 && flat(here, n.going.path[0]) < PASSED * 0.5 && flat(n.going.path[0], aim) > THERE {
                n.going.give_up();
            }
        } else {
            n.going.give_up();
        }
    }

    // A shut door in its way is opened after a moment, as the player would. True while it waits for that.
    fn npc_door(&mut self, world: &mut World, n: &mut Npc) -> bool {
        let p = n.place();
        let (dx, dy) = (n.going.next[0] - p[0], n.going.next[1] - p[1]);
        let long = (dx * dx + dy * dy).sqrt();
        let found = if long > 1.0 { world.door_ahead(p[0], p[1], p[2], BODY_RADIUS, dx / long, dy / long, DOOR_TOUCH, 0.5) } else { None };
        match found {
            Some(at) if !world.door_barred(at) && world.beam_at(at).is_none() => {
                n.going.door += STEP;
                // (one that gets out of a house that comes down does not stop to open it)
                if n.going.door >= DOOR_WAIT || n.going.goal.map_or(false, |g| g.what == FLEES_IT) {
                    let (x, y, z) = world.door_place(at);
                    world.set_door(at, true);
                    self.event(EventKind::Door, x, y, z, BY_ANOTHER);
                    n.going.door = 0.0;
                }
                true
            }
            _ => {
                n.going.door = 0.0;
                false
            }
        }
    }

    // The leaf of an open door stands in the way of one that gets nowhere: it is shut, as the player would, unless somebody is in the doorway. (The ways
    // through a house take no notice of open doors: with a chair beside it a leaf can close half a room.)
    fn npc_leaf(&mut self, world: &mut World, n: &Npc) -> bool {
        let p = n.place();
        let (dx, dy) = (n.going.next[0] - p[0], n.going.next[1] - p[1]);
        let long = (dx * dx + dy * dy).sqrt();
        if long < 1.0 {
            return false;
        }
        match world.leaf_ahead(p[0], p[1], p[2], BODY_RADIUS, dx / long, dy / long, DOOR_TOUCH, 0.3) {
            Some(at) if !self.occupied(world, at) && !in_door(world, at, p[0], p[1], p[2], BODY_RADIUS - 1.0) => {
                let (x, y, z) = world.door_place(at);
                world.set_door(at, false);
                self.event(EventKind::Door, x, y, z, SHUT_BY_ANOTHER);
                true
            }
            _ => false,
        }
    }

    // Does an NPC, but the one whose step it is, stand in this hole of the house?
    pub(crate) fn npc_in(&self, b: &Block, s: &HouseSpec) -> bool {
        self.npcs.list.iter().any(|n| {
            let p = n.place();
            let (a, f) = to_local(s, p[0], p[1]);
            n.id != 0 && !n.dead && stands_in(b, a, f, p[2], BODY_RADIUS - 1.0)
        })
    }

    // Once a step: brings n.going up to date, opens a door that is in its way, and shuts one whose leaf is.
    pub fn npc_way(&mut self, world: &mut World, n: &mut Npc) {
        let p = n.place();
        let here = xy(p);
        let own = house_at(world, p[0], p[1], p[2]);
        n.going.indoors = own.is_some();
        let g = match n.going.goal {
            Some(g) => g,
            None => {
                n.going.forget();
                n.going.wait = 0.0;
                return;
            }
        };
        let to = g.at;
        let end = xy(to);
        // (the same place offered anew is still the same way)
        // (one that only moves a little, a leader walking ahead, does not start the count of its troubles anew)
        let moved = flat(end, xy(n.going.goal_at)).max((to[2] - n.going.goal_at[2]).abs());
        if moved > 48.0 {
            n.going.goal_at = to;
            n.going.forget();
            n.going.wait = 0.0;
            n.going.lost = false;
            if moved > 150.0 {
                n.going.stuck = 0;
                n.going.aside = 0.0;
            }
        }
        let goal = house_at(world, to[0], to[1], to[2]);
        let far = flat(here, end);
        n.going.there = far < THERE && match goal {
            Some(h) => own == Some(h) && (p[2] - to[2]).abs() < 40.0,
            None => own.is_none(),
        };
        if n.going.there {
            n.going.forget();
            n.going.next = end;
            n.going.left = far;
            n.going.lost = false;
            n.going.wait = 0.0;
            n.going.stuck = 0;
            return;
        }
        if n.going.wait > 0.0 {
            n.going.wait -= STEP;
            n.going.lost = n.going.wait > 0.0;
            n.going.next = here;
            n.going.left = far;
            return;
        }
        let waits = self.npc_door(world, n);
        // does it get on? (one that does not want to walk is not stuck)
        let walks = n.controls.ahead * n.controls.ahead + n.controls.aside * n.controls.aside > 0.1;
        if !walks || waits {
            n.going.mark = here;
            n.going.mark_t = 0.0;
        } else {
            n.going.mark_t += STEP;
            if n.going.mark_t >= HEADWAY {
                let got = flat(here, n.going.mark);
                n.going.mark = here;
                n.going.mark_t = 0.0;
                if got > 90.0 {
                    n.going.stuck = 0;
                } else if got < 30.0 {
                    n.going.stuck += 1;
                    if n.going.stuck >= TRIES {
                        n.going.give_up();
                        n.going.next = here;
                        n.going.left = far;
                        return;
                    }
                    if self.npc_leaf(world, n) {
                        n.going.forget();
                        n.going.next = here;
                        n.going.left = far;
                        return;
                    }
                    // aside and a little back
                    let (dx, dy) = (n.going.next[0] - p[0], n.going.next[1] - p[1]);
                    let long = (dx * dx + dy * dy).sqrt().max(1.0);
                    let side = if n.rng.next_u32() & 1 == 0 { 1.0 } else { -1.0 };
                    let (ux, uy) = (dx / long, dy / long);
                    n.going.next = [p[0] + (-uy * side - ux * 0.4) * 60.0, p[1] + (ux * side - uy * 0.4) * 60.0];
                    n.going.aside = ASIDE_FOR;
                }
            }
        }
        if n.going.aside > 0.0 {
            n.going.aside -= STEP;
            if n.going.aside <= 0.0 {
                n.going.forget();
            }
            return;
        }
        n.going.age += STEP;
        while n.going.at + 1 < n.going.path.len() && flat(here, n.going.path[n.going.at]) < PASSED {
            n.going.at += 1;
        }
        let done = n.going.at >= n.going.path.len() || flat(here, n.going.path[n.going.at]) < PASSED;
        let often = if own.is_some() || n.going.through.is_some() { AGAIN_IN } else { AGAIN };
        if n.going.age >= often || done && n.going.age >= 2.0 * STEP {
            self.npc_plan(world, n, to, own, goal);
        }
        if n.going.at >= n.going.path.len() {
            n.going.next = here;
            n.going.left = far;
            return;
        }
        n.going.next = n.going.path[n.going.at];
        let mut left = flat(here, n.going.next) + n.going.tail;
        for k in (n.going.at + 1)..n.going.path.len() {
            left += flat(n.going.path[k - 1], n.going.path[k]);
        }
        n.going.left = left;
    }

    // ---- room --------------------------------------------------------------------------------------------------------------

    // How far it could walk, units, up to ROOM: the k-th value along the world yaw k * 2 pi / WAYS (whose forward is (-sin yaw, -cos yaw)).
    pub fn npc_room(&mut self, world: &World, n: &Npc) -> [f32; WAYS] {
        let p = n.place();
        let here = xy(p);
        let reach = ROOM as f64;
        let w = &mut self.npcs.ways;
        gather(world, [p[0] - reach - ROOMY, p[1] - reach - ROOMY], [p[0] + reach + ROOMY, p[1] + reach + ROOMY], p[2], true, &mut w.houses, &mut w.walls);
        w.walls.extend_from_slice(&w.hot);
        // water: looked for along the ways only if there is some about
        let mut dirs = [[0.0f64; 2]; WAYS];
        let mut wet = false;
        for k in 0..WAYS {
            let yaw = TWO_PI * (k as f32) / (WAYS as f32);
            dirs[k] = [-(sin(yaw) as f64), -(cos(yaw) as f64)];
            for far in [0.33, 0.66, 1.0] {
                wet = wet || world.water_over(p[0] + dirs[k][0] * reach * far, p[1] + dirs[k][1] * reach * far) > 0.0;
            }
        }
        wet = wet && !n.swims();
        let mut out = [ROOM; WAYS];
        for k in 0..WAYS {
            let d = dirs[k];
            let mut best = reach;
            for o in w.walls.iter() {
                best = ray(o, here, d, ROOMY, best);
            }
            if wet {
                let mut far = 30.0;
                while far < best + 30.0 {
                    let at = far.min(best);
                    if world.water_over(p[0] + d[0] * at, p[1] + d[1] * at) > WADED {
                        best = (far - 30.0).max(0.0);
                        break;
                    }
                    far += 30.0;
                }
            }
            out[k] = best as f32;
        }
        out
    }
}

// ---- cover ----------------------------------------------------------------------------------------------------------------

// A place that might do, before it has been looked at closely.
#[derive(Clone, Copy)]
struct Maybe {
    at: [f64; 2],
    worth: f64,
}

const WEIGHED: usize = 60; // the best are kept,
const LOOKED_AT: usize = 26; // and so many of them looked at closely

// What a look is stopped by (the things World::sight_blocked knows, of those that are high enough to crouch behind).
fn stops_a_look(o: &Obstacle) -> bool {
    (o.kind == KIND_BOX || o.kind == KIND_CAR || o.kind == KIND_TRUNK || o.kind == KIND_ROCK || o.kind == KIND_STAND) && o.top + o.rise - o.z0 >= COVER_CHEST
}

// The first of them that stands between, on the plan.
fn blocker(walls: &Vec<Obstacle>, eye: [f64; 2], q: [f64; 2]) -> Option<usize> {
    for i in 0..walls.len() {
        if stops_a_look(&walls[i]) && crosses(&walls[i], eye, q, 0.0) {
            return Some(i);
        }
    }
    None
}

// Puts q, behind the obstacle o, among the places that might do, by what is to be said for it at a first sight.
fn weigh(maybe: &mut Vec<Maybe>, o: &Obstacle, q: [f64; 2], here: [f64; 2], eye: [f64; 2], toward: [f64; 2], reach: f64) {
    let off = flat(q, here);
    if off > reach || flat(q, eye) < 100.0 || maybe.iter().any(|m| flat(m.at, q) < 12.0) {
        return;
    }
    // near, not towards the enemy, and behind something broad
    let closer = if off > 1.0 { (((q[0] - here[0]) * toward[0] + (q[1] - here[1]) * toward[1]) / off).max(0.0) } else { 0.0 };
    let broad = if o.kind == KIND_TRUNK { 0.0 } else { 1.0 };
    let worth = 0.6 * (1.0 - off / reach.max(1.0)) + 0.25 * (1.0 - closer) + 0.15 * broad;
    if maybe.len() < WEIGHED || worth > maybe[maybe.len() - 1].worth {
        let mut i = maybe.len();
        while i > 0 && maybe[i - 1].worth < worth {
            i -= 1;
        }
        maybe.insert(i, Maybe { at: q, worth: worth });
        maybe.truncate(WEIGHED);
    }
}

fn place_id(p: [f64; 2]) -> u32 {
    let (x, y) = ((p[0] / 16.0).floor() as i32, (p[1] / 16.0).floor() as i32);
    (x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663)) as u32
}

// Where the line from p along the unit vector d leaves the footprint grown by r, from p's side of it on; p itself if it never is inside.
fn leaves(o: &Obstacle, p: [f64; 2], d: [f64; 2], r: f64) -> [f64; 2] {
    let (px, py) = (p[0] - o.x, p[1] - o.y);
    let t = if !o.is_box() {
        let b = px * d[0] + py * d[1];
        let disc = b * b - (px * px + py * py - (o.hu + r) * (o.hu + r));
        if disc > 0.0 { -b + disc.sqrt() } else { 0.0 }
    } else {
        let from = [px * o.ux + py * o.uy, py * o.ux - px * o.uy];
        let go = [d[0] * o.ux + d[1] * o.uy, d[1] * o.ux - d[0] * o.uy];
        let half = [o.hu + r, o.hv + r];
        let mut t0 = -1.0e9f64;
        let mut t1 = 1.0e9f64;
        for k in 0..2 {
            if go[k].abs() < 1.0e-9 {
                if from[k].abs() >= half[k] {
                    t1 = -1.0e9;
                }
                continue;
            }
            let u = (-half[k] - from[k]) / go[k];
            let v = (half[k] - from[k]) / go[k];
            t0 = t0.max(u.min(v));
            t1 = t1.min(u.max(v));
        }
        if t0 < t1 { t1 } else { 0.0 }
    };
    [p[0] + d[0] * t, p[1] + d[1] * t]
}

impl Survival {
    // Where somebody at `at` could stand, no farther off than `reach`, so that eyes at `from` do not see one who crouches there: the best first.
    pub fn npc_cover(&mut self, world: &World, at: [f64; 3], from: [f64; 3], reach: f64, out: &mut Vec<Spot>) {
        out.clear();
        let here = xy(at);
        let eye = xy(from);
        let w = &mut self.npcs.ways;
        gather(world, [at[0] - reach, at[1] - reach], [at[0] + reach, at[1] + reach], at[2], false, &mut w.houses, &mut w.walls);
        let apart = flat(here, eye).max(1.0);
        let toward = [(eye[0] - here[0]) / apart, (eye[1] - here[1]) / apart];
        // behind everything that stops a look: in the middle of its shadow, and near the two edges of it
        let mut maybe: Vec<Maybe> = Vec::new();
        for o in w.walls.iter() {
            // (too low to be behind, or too far)
            if !stops_a_look(o) || flat([o.x, o.y], here) > reach + o.hu + o.hv {
                continue;
            }
            let long = flat([o.x, o.y], eye).max(1.0);
            let u = [(o.x - eye[0]) / long, (o.y - eye[1]) / long];
            let v = [-u[1], u[0]];
            // how wide it is to the eye: the slopes of its two edges, to the line through its middle
            let (mut low, mut high) = (0.0f64, 0.0f64);
            if o.is_box() {
                for c in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    let x = o.x + o.ux * o.hu * c.0 - o.uy * o.hv * c.1 - eye[0];
                    let y = o.y + o.uy * o.hu * c.0 + o.ux * o.hv * c.1 - eye[1];
                    let slope = (x * v[0] + y * v[1]) / (x * u[0] + y * u[1]).max(1.0);
                    low = low.min(slope);
                    high = high.max(slope);
                }
            } else {
                high = o.hu / (long * long - o.hu * o.hu).max(1.0).sqrt();
                low = -high;
            }
            let inset = 10.0 / long;
            for k in 0..3 {
                let slope = if k == 0 { high - inset } else if k == 1 { low + inset } else { (low + high) * 0.5 };
                if k < 2 && (high - low) < 2.0 * inset {
                    continue;
                }
                let w_long = (1.0 + slope * slope).sqrt();
                let ray = [(u[0] + v[0] * slope) / w_long, (u[1] + v[1] * slope) / w_long];
                let near = [eye[0] + ray[0] * long * w_long, eye[1] + ray[1] * long * w_long];
                // where that line comes out behind it, and farther along it the point nearest to the one who looks for cover
                let out = leaves(o, near, ray, BODY_RADIUS + 3.0);
                let on = (here[0] - out[0]) * ray[0] + (here[1] - out[1]) * ray[1];
                // (a little farther too: at a wall that stands aslant, the step to the side needs the room)
                for more in [0.0, 36.0, 90.0] {
                    weigh(&mut maybe, o, [out[0] + ray[0] * more, out[1] + ray[1] * more], here, eye, toward, reach);
                }
                if on > 40.0 && k < 2 {
                    weigh(&mut maybe, o, [out[0] + ray[0] * on, out[1] + ray[1] * on], here, eye, toward, reach);
                }
            }
        }
        // and round about, where somebody's shadow begins: hidden, and out of it a step to one side (on the plan alone, so far)
        for k in 0..96 {
            let yaw = TWO_PI * ((k % 16) as f32) / 16.0;
            let off = (reach * ((k / 16 + 1) as f64) / 6.0 - 6.0).max(30.0);
            let q = [here[0] + (cos(yaw) as f64) * off, here[1] + (sin(yaw) as f64) * off];
            let d = flat(q, eye).max(1.0);
            let (sx, sy) = ((eye[1] - q[1]) / d * SIDE_STEP, (q[0] - eye[0]) / d * SIDE_STEP);
            let by = match blocker(&w.walls, eye, q) {
                Some(i) => i,
                None => continue,
            };
            if blocker(&w.walls, eye, [q[0] + sx, q[1] + sy]).is_none() || blocker(&w.walls, eye, [q[0] - sx, q[1] - sy]).is_none() {
                weigh(&mut maybe, &w.walls[by], q, here, eye, toward, reach);
            }
        }
        let mut looked = 0;
        for k in 0..maybe.len() {
            if out.len() >= 4 || looked >= LOOKED_AT {
                break;
            }
            let q = maybe[k].at;
            if out.iter().any(|s| flat(xy(s.at), q) < 48.0) || w.walls.iter().any(|o| holds(o, q, CLEAR)) || world.water_over(q[0], q[1]) > 0.0 {
                continue;
            }
            let z = world.stand(q[0], q[1], world.footing(q[0], q[1]));
            let (mut x, mut y) = (q[0], q[1]);
            world.collide_circle(&mut x, &mut y, BODY_RADIUS, z, &mut w.spare);
            if (x - q[0]).abs() + (y - q[1]).abs() > 0.1 || world.indoors(q[0], q[1], z + 30.0) {
                continue;
            }
            looked += 1;
            if world.sight_blocked(from, [q[0], q[1], z + COVER_CHEST], &mut w.spare).is_none() || world.sight_blocked(from, [q[0], q[1], z + COVER_HEAD], &mut w.spare).is_none() {
                continue;
            }
            // to which side does a step give a line? Or is it over the top?
            let d = flat(q, eye).max(1.0);
            let (fx, fy) = ((eye[0] - q[0]) / d, (eye[1] - q[1]) / d);
            let first = if place_id(q) & 1 == 0 { 1 } else { -1 };
            let mut side = None;
            for s in [first, -first] {
                // (facing `from`, its left is (fy, -fx))
                let b = [q[0] + fy * (s as f64) * SIDE_STEP, q[1] - fx * (s as f64) * SIDE_STEP];
                if line_free(world, &w.walls, q, b, false) && world.sight_blocked(from, [b[0], b[1], z + STANDING], &mut w.spare).is_none() {
                    side = Some(s as i8);
                    break;
                }
            }
            if side.is_none() && world.sight_blocked(from, [q[0], q[1], z + STANDING], &mut w.spare).is_none() {
                side = Some(0);
            }
            if let Some(side) = side {
                out.push(Spot { what: COVER, id: place_id(q), at: [q[0], q[1], z], worth: maybe[k].worth.max(0.0).min(1.0), side: side });
            }
        }
    }
}
