// housestairs - the stair of a family house. Ports these of ZombieGame's public/stairs.js: planStairsSteps (the residential path
// only), houseCandidates, wallBoxes, doorClearance, roomsReachable, stairBlockers, the constants STAIR_W, STAIR_LEN, LANDING,
// WALKER_RADIUS, STEP; and of stairs-reach.js: reachableFrom.
// Left out: the commercial and legacy paths, `reserved` (always empty here), the stairwell and basement cases, and the case of a
// plan with no upper floor (the game does not plan a bungalow stair; planStairs returns None for it, see plan_stairs).
// Ours, not the original's: a house of three storeys (the original has none). Its flights stand one above the other, so the one search
// finds them all: a place counts only if it passes on every upper floor what the original asks of the first (`fits_above`).
// The stair search draws from its rng once for every candidate it pushes (the tie-break key), so the order of the candidates
// decides the draws: the loops below are the original's loops.
// The flood fill of reachableFrom runs over a map of blocked nodes that the walls mark (the original asks each node about the walls
// hashed near it; the set of blocked nodes is the same, so the answer is the same).
// std only; the walls, boxes and grids are plain Vecs.

use crate::houserooms::{Plan, Door, KIND_FRONT, BATHROOM, HALL, LIVING, BEDROOM};
use crate::housewalls::{Piece, T_DOOR, T_WALL, T_WALL2, T_WALL3, plan_template};
use crate::housewfc::HouseRng;
use crate::organic_rng::js_round;

pub const STAIR_W: i32 = 3;
pub const STAIR_LEN: i32 = 6;
pub const WALKER_RADIUS: f64 = 17.0;
pub const STEP: f64 = 10.0;
pub const LANDING: i32 = 2;
pub const DOOR_CLEAR: i32 = 2;
pub const CELL: i32 = 20;
pub const RAIL: f64 = 4.0;

#[derive(Clone, Copy)]
pub struct Rect {
    pub i: i32,
    pub j: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Copy)]
pub struct BoxF {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

// The stair of planStairs: its footprint (i, j, w, h) and its two end cells, lo (the entry) and hi (the top).
#[derive(Clone, Copy)]
pub struct Stair {
    pub i: i32,
    pub j: i32,
    pub w: i32,
    pub h: i32,
    pub lo: (i32, i32),
    pub hi: (i32, i32),
}

#[derive(Clone, Copy)]
struct Cand {
    i: i32,
    j: i32,
    w: i32,
    h: i32,
    lo: (i32, i32),
    hi: (i32, i32),
    zone: Rect,
    axis_i: bool,
    dir: i32,
    key: f64,
}

// The cell footprint of a piece (pieceCells of house-templates.js): rotation 1 swaps the two.
fn footprint(p: &Piece) -> (i32, i32) {
    let (cw, ch) = match p.typ {
        T_WALL => (4, 1),
        T_WALL2 => (2, 1),
        T_WALL3 => (3, 1),
        _ => (1, 1),
    };
    if p.rotation == 1 {
        (ch, cw)
    } else {
        (cw, ch)
    }
}

// wallBoxes(template): a box per solid piece; a jamb stub uses its own box.
pub fn wall_boxes(pieces: &Vec<Piece>) -> Vec<BoxF> {
    let mut out: Vec<BoxF> = Vec::new();
    for p in pieces.iter() {
        if p.typ == T_DOOR {
            continue;
        }
        if p.stub {
            let b = p.bx;
            out.push(BoxF {
                x: (b[0] as f64 + b[2] as f64) / 2.0,
                y: (b[1] as f64 + b[3] as f64) / 2.0,
                w: (b[2] - b[0]) as f64,
                h: (b[3] - b[1]) as f64,
            });
            continue;
        }
        let (cw, ch) = footprint(p);
        out.push(BoxF {
            x: (p.cell_x as f64 + cw as f64 / 2.0) * CELL as f64,
            y: (p.cell_y as f64 + ch as f64 / 2.0) * CELL as f64,
            w: (cw * CELL) as f64,
            h: (ch * CELL) as f64,
        });
    }
    out
}

// doorClearance: the door's cells plus DOOR_CLEAR cells on both sides of its wall.
fn door_clearance(d: &Door) -> Rect {
    if d.rotation == 1 {
        Rect { i: d.cell_x - DOOR_CLEAR, j: d.cell_y, w: 2 * DOOR_CLEAR + 1, h: d.w }
    } else {
        Rect { i: d.cell_x, j: d.cell_y - DOOR_CLEAR, w: d.w, h: 2 * DOOR_CLEAR + 1 }
    }
}

fn rects_overlap(a: &Rect, b: &Rect) -> bool {
    a.i < b.i + b.w && b.i < a.i + a.w && a.j < b.j + b.h && b.j < a.j + a.h
}

// The room of a fine cell (i, j) of a house plan, or -1 where the grid has none (JS undefined or null).
fn room_at(plan: &Plan, i: i32, j: i32) -> i32 {
    let r = j.div_euclid(UNIT_CELLS);
    let c = i.div_euclid(UNIT_CELLS);
    if r < 0 || c < 0 || (r as usize) >= plan.fine_of.len() || (c as usize) >= plan.fine_of[r as usize].len() {
        return -1;
    }
    plan.fine_of[r as usize][c as usize]
}

const UNIT_CELLS: i32 = 6;

fn room_type(plan: &Plan, id: i32) -> i32 {
    if id < 0 || (id as usize) >= plan.rooms.len() {
        return -1;
    }
    plan.rooms[id as usize].typ as i32
}

// stairRooms(plan) for a house: the halls, or the living rooms when there is no hall.
fn stair_rooms(plan: &Plan) -> Vec<i32> {
    let mut halls: Vec<i32> = Vec::new();
    let mut livings: Vec<i32> = Vec::new();
    for r in plan.rooms.iter() {
        if r.typ == HALL {
            halls.push(r.id);
        } else if r.typ == LIVING {
            livings.push(r.id);
        }
    }
    if halls.len() > 0 {
        halls
    } else {
        livings
    }
}

// The flat-array solid cells of a template (solidCells): every piece but a door, in a plan-sized grid. A write past the
// end of the array is dropped, and a row overflow lands in the next row, as in the original's typed array.
fn solid_cells(plan: &Plan, pieces: &Vec<Piece>) -> Vec<bool> {
    let cw = plan.cw;
    let ch = plan.ch;
    let len = (cw * ch) as usize;
    let mut cells: Vec<bool> = vec![false; len];
    for p in pieces.iter() {
        if p.typ == T_DOOR {
            continue;
        }
        let (fw, fh) = footprint(p);
        for i in p.cell_x..(p.cell_x + fw) {
            for j in p.cell_y..(p.cell_y + fh) {
                let idx = j * cw + i;
                if idx >= 0 && (idx as usize) < len {
                    cells[idx as usize] = true;
                }
            }
        }
    }
    cells
}

// A flat-index read: -1 (false) outside the array.
fn flat_bool(v: &Vec<bool>, idx: i32) -> bool {
    idx >= 0 && (idx as usize) < v.len() && v[idx as usize]
}

// houseCandidates(plan, template, rng, upperTemplate): the flights on a wall run with a clear lane, sorted by key.
fn house_candidates(plan: &Plan, ground: &Vec<Piece>, rng: &mut HouseRng, upper_pieces: &Vec<Piece>) -> Vec<Cand> {
    let cw = plan.cw;
    let ch = plan.ch;
    let walls = solid_cells(plan, ground);
    let upper_walls = solid_cells(plan, upper_pieces);
    let mut clears: Vec<Rect> = Vec::new();
    for d in plan.doors.iter() {
        clears.push(door_clearance(d));
    }
    if plan.upper.len() > 0 {
        for d in plan.upper[0].doors.iter() {
            clears.push(door_clearance(d));
        }
    }
    // continuous wall runs: (axis_i, cross, start, end)
    let mut runs: Vec<(bool, i32, i32, i32)> = Vec::new();
    for axis_i in [true, false].iter() {
        let axis_i = *axis_i;
        let along = if axis_i { cw } else { ch };
        let across = if axis_i { ch } else { cw };
        for cross in 0..across {
            let mut start = 0;
            for k in 0..=along {
                let wall_here = if axis_i { flat_bool(&walls, cross * cw + k) } else { flat_bool(&walls, k * cw + cross) };
                if k < along && wall_here {
                    continue;
                }
                if k - start >= STAIR_LEN {
                    runs.push((axis_i, cross, start, k));
                }
                start = k + 1;
            }
        }
    }
    // the walk from the front door through doorways (ground walls), the steps to every open cell
    let front = plan.doors.iter().find(|d| d.kind == KIND_FRONT);
    let front = match front {
        Some(f) => *f,
        None => return Vec::new(),
    };
    let fy_cell = std::cmp::min(ch - 1, front.cell_y);
    let fx_cell = std::cmp::min(cw - 1, front.cell_x + front.w / 2);
    let mut walk: Vec<i32> = vec![-1; (cw * ch) as usize];
    let mut queue: Vec<i32> = vec![fy_cell * cw + fx_cell];
    walk[queue[0] as usize] = 0;
    let mut q = 0;
    while q < queue.len() {
        let c = queue[q];
        q += 1;
        let ci = c % cw;
        let nbs: [i32; 4] = [if ci > 0 { c - 1 } else { -1 }, if ci < cw - 1 { c + 1 } else { -1 }, c - cw, c + cw];
        for &n in nbs.iter() {
            if n < 0 || (n as usize) >= walk.len() || walk[n as usize] >= 0 || walls[n as usize] {
                continue;
            }
            walk[n as usize] = walk[c as usize] + 1;
            queue.push(n);
        }
    }
    let upper_plan = if plan.upper.len() > 0 { &plan.upper[0] } else { plan };
    let stride = cw + 1;
    let mut out: Vec<Cand> = Vec::new();
    for room_id in stair_rooms(plan).iter() {
        let room_id = *room_id;
        let len = (stride * (ch + 1)) as usize;
        let mut floor_prefix: Vec<i32> = vec![0; len];
        let mut upper_prefix: Vec<i32> = vec![0; len];
        for j in 0..ch {
            for i in 0..cw {
                let k = ((j + 1) * stride + i + 1) as usize;
                let cell = (j * cw + i) as usize;
                let blocked = walls[cell] || room_at(plan, i, j) != room_id;
                let b = if blocked { 1 } else { 0 };
                floor_prefix[k] = b + floor_prefix[k - 1] + floor_prefix[k - stride as usize] - floor_prefix[k - stride as usize - 1];
                let upper_missing = room_at(upper_plan, i, j) < 0;
                let u_block = blocked || upper_walls[cell] || upper_missing;
                let ub = if u_block { 1 } else { 0 };
                upper_prefix[k] = ub + upper_prefix[k - 1] + upper_prefix[k - stride as usize] - upper_prefix[k - stride as usize - 1];
            }
        }
        let room = &plan.rooms[room_id as usize];
        let mut xs: Vec<i32> = Vec::new();
        let mut ys: Vec<i32> = Vec::new();
        for &(ux, uy) in room.units.iter() {
            xs.push(ux * UNIT_CELLS);
            ys.push(uy * UNIT_CELLS);
        }
        let mut xmin = i32::MAX;
        let mut xmax = i32::MIN;
        let mut ymin = i32::MAX;
        let mut ymax = i32::MIN;
        for &x in xs.iter() {
            if x < xmin {
                xmin = x;
            }
            if x + UNIT_CELLS > xmax {
                xmax = x + UNIT_CELLS;
            }
        }
        for &y in ys.iter() {
            if y < ymin {
                ymin = y;
            }
            if y + UNIT_CELLS > ymax {
                ymax = y + UNIT_CELLS;
            }
        }
        for &(axis_i, cross, run_start, run_end) in runs.iter() {
            let w = if axis_i { STAIR_LEN } else { STAIR_W };
            let h = if axis_i { STAIR_W } else { STAIR_LEN };
            for side in [-1i32, 1i32].iter() {
                let side = *side;
                let mut start = run_start;
                while start <= run_end - STAIR_LEN {
                    let i = if axis_i { start } else { cross + if side < 0 { 1 } else { -w } };
                    let j = if axis_i { cross + if side < 0 { 1 } else { -h } } else { start };
                    let zone = if axis_i {
                        Rect { i: i - LANDING, j, w: w + 2 * LANDING, h }
                    } else {
                        Rect { i, j: j - LANDING, w, h: h + 2 * LANDING }
                    };
                    let mut clash = false;
                    for k in clears.iter() {
                        if rects_overlap(&zone, k) {
                            clash = true;
                        }
                    }
                    if clash || !clear(&zone, &upper_prefix, cw, ch, stride) {
                        start += 1;
                        continue;
                    }
                    let lane = if axis_i {
                        Rect { i, j: if side < 0 { j + h } else { j - 3 }, w, h: 3 }
                    } else {
                        Rect { i: if side < 0 { i + w } else { i - 3 }, j, w: 3, h }
                    };
                    if !clear(&lane, &floor_prefix, cw, ch, stride) {
                        start += 1;
                        continue;
                    }
                    let outer = cross == 0 || cross == (if axis_i { ch } else { cw }) - 1;
                    // corners: two landing cells plus the cell the walker radius needs
                    let mut corner = false;
                    for k in [-LANDING - 2, -LANDING - 1, STAIR_LEN + LANDING, STAIR_LEN + LANDING + 1].iter() {
                        let a = start + *k;
                        let wall_here = if axis_i { flat_bool(&walls, j * cw + a) } else { flat_bool(&walls, a * cw + i) };
                        if wall_here {
                            corner = true;
                        }
                    }
                    for dir in [1i32, -1i32].iter() {
                        let dir = *dir;
                        let lo = if axis_i {
                            (if dir > 0 { i } else { i + w - 1 }, j + 1)
                        } else {
                            (i + 1, if dir > 0 { j } else { j + h - 1 })
                        };
                        let hi = if axis_i {
                            (if dir > 0 { i + w - 1 } else { i }, j + 1)
                        } else {
                            (i + 1, if dir > 0 { j + h - 1 } else { j })
                        };
                        let top = (hi.0 + if axis_i { dir } else { 0 }, hi.1 + if axis_i { 0 } else { dir });
                        let top_room = room_at(upper_plan, top.0, top.1);
                        let typ = room_type(upper_plan, top_room);
                        if typ < 0 || typ == BATHROOM as i32 {
                            continue;
                        }
                        let top_rank = if typ == HALL as i32 {
                            0
                        } else if typ == BEDROOM as i32 {
                            2
                        } else {
                            1
                        };
                        let step_idx = if axis_i { (lo.1) * cw + lo.0 - dir } else { (lo.1 - dir) * cw + lo.0 };
                        let steps = if step_idx >= 0 && (step_idx as usize) < walk.len() { walk[step_idx as usize] } else { -1 };
                        let steps = if steps < 0 { -1 } else { steps };
                        let distance = (if steps < 0 { 200 } else { std::cmp::min(steps, 200) }) as f64 * 0.5;
                        let long = if axis_i { xmax - xmin >= ymax - ymin } else { ymax - ymin >= xmax - xmin };
                        let int_part = top_rank * 10000 + if outer { 0 } else { 1000 } + if corner { 0 } else { 100 };
                        let mut key = int_part as f64;
                        key = key + distance;
                        key = key + (if long { 0 } else { 20 }) as f64;
                        key = key + rng.next() * 0.01;
                        out.push(Cand {
                            i,
                            j,
                            w,
                            h,
                            lo,
                            hi,
                            zone,
                            axis_i,
                            dir,
                            key,
                        });
                    }
                    start += 1;
                }
            }
        }
    }
    stable_sort_by_key(&mut out);
    out
}

// Stable sort by key (insertion sort: equal keys keep their order, as the original's sort does).
fn stable_sort_by_key(v: &mut Vec<Cand>) {
    let mut k = 1;
    while k < v.len() {
        let mut m = k;
        while m > 0 && v[m - 1].key > v[m].key {
            v.swap(m - 1, m);
            m -= 1;
        }
        k += 1;
    }
}

// The clear test of houseCandidates: no wall or room-less cell inside the rectangle, by the summed-area table.
fn clear(r: &Rect, prefix: &Vec<i32>, cw: i32, ch: i32, stride: i32) -> bool {
    if r.i < 0 || r.j < 0 || r.i + r.w > cw || r.j + r.h > ch {
        return false;
    }
    let a = (r.j * stride + r.i) as usize;
    let b = a + r.w as usize;
    let c = ((r.j + r.h) * stride + r.i) as usize;
    let d = c + r.w as usize;
    prefix[d] - prefix[b] - prefix[c] + prefix[a] == 0
}

// The reach of stairs-reach.js: which nodes a walker of `radius` can stand on, from a start, on a grid `step` apart.
pub struct Reach {
    pub gw: i32,
    pub gh: i32,
    pub visited: Vec<u8>,
    pub ok: bool,
    pub step: f64,
}

impl Reach {
    pub fn reaches(&self, x: f64, y: f64) -> bool {
        if !self.ok {
            return false;
        }
        let i = js_round(x / self.step) as i32;
        let j = js_round(y / self.step) as i32;
        if i < 0 || i >= self.gw || j < 0 || j >= self.gh {
            return false;
        }
        self.visited[(j * self.gw + i) as usize] == 1
    }
}

// Which nodes a walker of `radius` cannot stand on: too near the edge of the plan, or closer than the radius to a wall. Every wall marks
// the nodes round it, which is far less work than asking every node about every wall; the test itself is isWalkable's.
fn blocked_nodes(walls: &Vec<BoxF>, bw: f64, bh: f64, gw: i32, gh: i32, radius: f64, step: f64) -> Vec<bool> {
    let mut blocked: Vec<bool> = vec![false; (gw * gh) as usize];
    for j in 0..gh {
        for i in 0..gw {
            let node_x = i as f64 * step;
            let node_y = j as f64 * step;
            if node_x - radius < 0.0 || node_x + radius > bw || node_y - radius < 0.0 || node_y + radius > bh {
                blocked[(j * gw + i) as usize] = true;
            }
        }
    }
    for w in walls.iter() {
        let x0 = w.x - w.w / 2.0;
        let x1 = w.x + w.w / 2.0;
        let y0 = w.y - w.h / 2.0;
        let y1 = w.y + w.h / 2.0;
        let i0 = (((x0 - radius) / step).floor() as i32).max(0);
        let i1 = (((x1 + radius) / step).ceil() as i32).min(gw - 1);
        let j0 = (((y0 - radius) / step).floor() as i32).max(0);
        let j1 = (((y1 + radius) / step).ceil() as i32).min(gh - 1);
        for j in j0..(j1 + 1) {
            for i in i0..(i1 + 1) {
                let node_x = i as f64 * step;
                let node_y = j as f64 * step;
                let closest_x = if node_x < x0 {
                    x0
                } else if node_x > x1 {
                    x1
                } else {
                    node_x
                };
                let closest_y = if node_y < y0 {
                    y0
                } else if node_y > y1 {
                    y1
                } else {
                    node_y
                };
                let dx = node_x - closest_x;
                let dy = node_y - closest_y;
                if dx * dx + dy * dy < radius * radius {
                    blocked[(j * gw + i) as usize] = true;
                }
            }
        }
    }
    blocked
}

pub fn reachable_from(walls: &Vec<BoxF>, bw: f64, bh: f64, start: (f64, f64), radius: f64, step: f64) -> Reach {
    let gw = (bw / step).floor() as i32 + 1;
    let gh = (bh / step).floor() as i32 + 1;
    let total = (gw * gh) as usize;
    let mut visited: Vec<u8> = vec![0; total];
    let none = Reach { gw, gh, visited: Vec::new(), ok: false, step };
    let blocked = blocked_nodes(walls, bw, bh, gw, gh, radius, step);
    let mut sx = js_round(start.0 / step) as i32;
    let mut sy = js_round(start.1 / step) as i32;
    if sx < 0 {
        sx = 0;
    }
    if sx >= gw {
        sx = gw - 1;
    }
    if sy < 0 {
        sy = 0;
    }
    if sy >= gh {
        sy = gh - 1;
    }
    if blocked[(sy * gw + sx) as usize] {
        let mut found = false;
        let mut r: i32 = 1;
        while r <= 3 && !found {
            let mut di = -r;
            while di <= r && !found {
                let mut dj = -r;
                while dj <= r && !found {
                    if !(di.abs() != r && dj.abs() != r) {
                        let nx = sx + di;
                        let ny = sy + dj;
                        if nx >= 0 && nx < gw && ny >= 0 && ny < gh && !blocked[(ny * gw + nx) as usize] {
                            sx = nx;
                            sy = ny;
                            found = true;
                        }
                    }
                    dj += 1;
                }
                di += 1;
            }
            r += 1;
        }
        if !found {
            return none;
        }
    }
    // breadth-first flood, neighbours in the order left, right, up, down
    let mut qx: Vec<i32> = Vec::new();
    let mut qy: Vec<i32> = Vec::new();
    let mut head = 0;
    // enqueue of the original
    {
        let idx = (sy * gw + sx) as usize;
        visited[idx] = 1;
        qx.push(sx);
        qy.push(sy);
    }
    while head < qx.len() {
        let i = qx[head];
        let j = qy[head];
        head += 1;
        let nbs: [(i32, i32); 4] = [(i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1)];
        for &(ni, nj) in nbs.iter() {
            if ni < 0 || ni >= gw || nj < 0 || nj >= gh {
                continue;
            }
            let idx = (nj * gw + ni) as usize;
            if visited[idx] != 0 {
                continue;
            }
            if !blocked[idx] {
                visited[idx] = 1;
                qx.push(ni);
                qy.push(nj);
            } else {
                visited[idx] = 2;
            }
        }
    }
    Reach { gw, gh, visited, ok: true, step }
}

// roomsReachable(plan, reach): every room has a probe point the walker reaches (house plans: half-module units, probes 2 and 4).
fn rooms_reachable(plan: &Plan, reach: &Reach) -> bool {
    let size = UNIT_CELLS;
    let probes: [i32; 2] = [2, 4];
    for room in plan.rooms.iter() {
        let mut ok = false;
        for &(mx, my) in room.units.iter() {
            for &a in probes.iter() {
                for &b in probes.iter() {
                    let x = (size * mx + a) as f64 + 0.5;
                    let y = (size * my + b) as f64 + 0.5;
                    if reach.reaches(x * CELL as f64, y * CELL as f64) {
                        ok = true;
                    }
                }
            }
        }
        if !ok {
            return false;
        }
    }
    true
}

// A flight's walls: the two long rails and a cap at the end the walker cannot enter from (stairBlockers of stairs.js).
struct Flight {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    axis_x: bool,
    dir: i32,
}

fn stair_blockers(s: &Flight, floor: i32) -> Vec<BoxF> {
    // a flight from floor 0 to floor 1: it serves both
    let from = 0;
    let to = 1;
    if !(floor == from || floor == to) {
        return Vec::new();
    }
    let along = if s.axis_x { s.w } else { s.h };
    let across = if s.axis_x { s.h } else { s.w };
    let bx = |a: f64, c: f64, la: f64, lc: f64| -> BoxF {
        let lx = if s.axis_x { a } else { c };
        let ly = if s.axis_x { c } else { a };
        let w = if s.axis_x { la } else { lc };
        let h = if s.axis_x { lc } else { la };
        BoxF { x: s.x + lx, y: s.y + ly, w, h }
    };
    let sign = if floor == from { s.dir as f64 } else { -(s.dir as f64) };
    let cap_at = sign * (along / 2.0 + RAIL / 2.0);
    vec![
        bx(0.0, across / 2.0 + RAIL / 2.0, along, RAIL),
        bx(0.0, -across / 2.0 - RAIL / 2.0, along, RAIL),
        bx(cap_at, 0.0, RAIL, across),
    ]
}

// RAIL and the walker radius of the rails: the walker is tested with radius + 3 against the rails of a flight.
fn point_clear(p: (f64, f64), boxes: &Vec<BoxF>, bw: f64, bh: f64) -> bool {
    if !(p.0 >= WALKER_RADIUS && p.1 >= WALKER_RADIUS && p.0 <= bw - WALKER_RADIUS && p.1 <= bh - WALKER_RADIUS) {
        return false;
    }
    for b in boxes.iter() {
        let dx = f64_max(0.0, (p.0 - b.x).abs() - b.w / 2.0);
        let dy = f64_max(0.0, (p.1 - b.y).abs() - b.h / 2.0);
        if !(dx * dx + dy * dy >= WALKER_RADIUS * WALKER_RADIUS) {
            return false;
        }
    }
    true
}

fn f64_max(a: f64, b: f64) -> f64 {
    if a > b {
        a
    } else {
        b
    }
}

// An upper floor beyond the first, as the search for a flight that goes on through the house asks it.
struct Above<'a> {
    plan: &'a Plan,
    boxes: Vec<BoxF>,
    solid: Vec<bool>,
    clears: Vec<Rect>,
}

fn above_of(plan: &Plan) -> Above<'_> {
    let pieces = plan_template(plan).pieces;
    let mut clears: Vec<Rect> = Vec::new();
    for d in plan.doors.iter() {
        clears.push(door_clearance(d));
    }
    Above { plan: plan, boxes: wall_boxes(&pieces), solid: solid_cells(plan, &pieces), clears: clears }
}

// Can the flight `c` come up through this floor? No wall or door in its zone, its head not in a bathroom, and with the whole flight
// taken out of the floor every room, and the foot of a flight standing on it, is reached from its head.
fn fits_above(u: &Above, c: &Cand, after: (f64, f64), foot: (f64, f64), top: (f64, f64)) -> bool {
    for k in u.clears.iter() {
        if rects_overlap(&c.zone, k) {
            return false;
        }
    }
    let z = c.zone;
    for j in z.j..(z.j + z.h) {
        for i in z.i..(z.i + z.w) {
            if room_at(u.plan, i, j) < 0 || flat_bool(&u.solid, j * u.plan.cw + i) {
                return false;
            }
        }
    }
    let end = (c.hi.0 + if c.axis_i { c.dir } else { 0 }, c.hi.1 + if c.axis_i { 0 } else { c.dir });
    let typ = room_type(u.plan, room_at(u.plan, end.0, end.1));
    if typ < 0 || typ == BATHROOM as i32 {
        return false;
    }
    let bw = (u.plan.cw * CELL) as f64;
    let bh = (u.plan.ch * CELL) as f64;
    if !point_clear(foot, &u.boxes, bw, bh) || !point_clear(top, &u.boxes, bw, bh) {
        return false;
    }
    let mut walls = u.boxes.clone();
    walls.push(BoxF {
        x: (c.i as f64 + c.w as f64 / 2.0) * CELL as f64,
        y: (c.j as f64 + c.h as f64 / 2.0) * CELL as f64,
        w: (c.w * CELL) as f64,
        h: (c.h * CELL) as f64,
    });
    let reach = reachable_from(&walls, bw, bh, after, WALKER_RADIUS, STEP);
    reach.reaches(foot.0, foot.1) && reach.reaches(top.0, top.1) && rooms_reachable(u.plan, &reach)
}

fn cell_point(i: f64, j: f64) -> (f64, f64) {
    ((i + 0.5) * CELL as f64, (j + 0.5) * CELL as f64)
}

// planStairs(plan, template, rng) for a family house: the first candidate, in key order, that a walker can use from the front door
// on the ground floor and from the stair's top on the upper floor (on each of them, where there are two). None for a fallback plan or a plan with no upper floor.
pub fn plan_stairs(plan: &Plan, ground: &Vec<Piece>, rng: &mut HouseRng) -> Option<Stair> {
    if plan.fallback || plan.upper.len() == 0 {
        return None;
    }
    let upper_plan = &plan.upper[0];
    let upper_pieces = plan_template(upper_plan).pieces;
    let list = house_candidates(plan, ground, rng, &upper_pieces);
    let bw = (plan.cw * CELL) as f64;
    let bh = (plan.ch * CELL) as f64;
    let ground_boxes = wall_boxes(ground);
    let upper_boxes = wall_boxes(&upper_pieces);
    let mut clears: Vec<Rect> = Vec::new();
    for d in plan.doors.iter() {
        clears.push(door_clearance(d));
    }
    let mut upper_clears: Vec<Rect> = Vec::new();
    for d in upper_plan.doors.iter() {
        upper_clears.push(door_clearance(d));
    }
    let front = match plan.doors.iter().find(|d| d.kind == KIND_FRONT) {
        Some(f) => *f,
        None => return None,
    };
    let entry_j = if front.cell_y == 0 { 1 } else { front.cell_y - 1 };
    let entry = cell_point((front.cell_x + 1) as f64, entry_j as f64);
    let mut higher: Vec<Above> = Vec::new();
    for k in 1..plan.upper.len() {
        higher.push(above_of(&plan.upper[k]));
    }
    let mut finalists = 0;
    for c in list.iter() {
        let mut clash = false;
        for k in clears.iter() {
            if rects_overlap(&c.zone, k) {
                clash = true;
            }
        }
        if clash {
            continue;
        }
        for k in upper_clears.iter() {
            if rects_overlap(&c.zone, k) {
                clash = true;
            }
        }
        if clash {
            continue;
        }
        let end_point = |end: (i32, i32), amount: i32| -> (f64, f64) {
            cell_point((end.0 + if c.axis_i { amount } else { 0 }) as f64, (end.1 + if c.axis_i { 0 } else { amount }) as f64)
        };
        let after = end_point(c.hi, c.dir);
        let door2 = end_point(c.lo, -c.dir * LANDING);
        let top2 = end_point(c.hi, c.dir * LANDING);
        if !point_clear(door2, &ground_boxes, bw, bh) || !point_clear(door2, &upper_boxes, bw, bh) || !point_clear(top2, &upper_boxes, bw, bh) {
            continue;
        }
        let mut on_up = true;
        for u in higher.iter() {
            on_up = on_up && fits_above(u, c, after, door2, top2);
        }
        if !on_up {
            continue;
        }
        let f = finalists;
        finalists += 1;
        if f >= 3 {
            break;
        }
        let block = BoxF {
            x: (c.i as f64 + c.w as f64 / 2.0) * CELL as f64,
            y: (c.j as f64 + c.h as f64 / 2.0) * CELL as f64,
            w: (c.w * CELL) as f64,
            h: (c.h * CELL) as f64,
        };
        let mut upper_walls = upper_boxes.clone();
        upper_walls.push(block);
        let upper_reach = reachable_from(&upper_walls, bw, bh, after, WALKER_RADIUS, STEP);
        if !upper_reach.reaches(door2.0, door2.1) || !upper_reach.reaches(top2.0, top2.1) {
            continue;
        }
        if !rooms_reachable(upper_plan, &upper_reach) {
            continue;
        }
        let mut around_walls = ground_boxes.clone();
        around_walls.push(block);
        let around = reachable_from(&around_walls, bw, bh, entry, WALKER_RADIUS, STEP);
        if !around.reaches(door2.0, door2.1) || !rooms_reachable(plan, &around) {
            continue;
        }
        // the flight with its rails, walked by a slightly fatter walker
        let ws = Flight {
            x: (c.i as f64 + c.w as f64 / 2.0) * CELL as f64,
            y: (c.j as f64 + c.h as f64 / 2.0) * CELL as f64,
            w: (c.w * CELL) as f64,
            h: (c.h * CELL) as f64,
            axis_x: c.axis_i,
            dir: c.dir,
        };
        let dirf = c.dir as f64;
        let foot = (
            ws.x - if ws.axis_x { dirf * (ws.w / 2.0 + 10.0) } else { 0.0 },
            ws.y - if !ws.axis_x { dirf * (ws.h / 2.0 + 10.0) } else { 0.0 },
        );
        let mut railed_walls = ground_boxes.clone();
        for b in stair_blockers(&ws, 0).into_iter() {
            railed_walls.push(b);
        }
        let railed = reachable_from(&railed_walls, bw, bh, entry, WALKER_RADIUS + 3.0, STEP);
        if !railed.reaches(foot.0, foot.1) || !rooms_reachable(plan, &railed) {
            continue;
        }
        let head = (
            ws.x + if ws.axis_x { dirf * (ws.w / 2.0 + 10.0) } else { 0.0 },
            ws.y + if !ws.axis_x { dirf * (ws.h / 2.0 + 10.0) } else { 0.0 },
        );
        let mut upper_rail = upper_boxes.clone();
        for b in stair_blockers(&ws, 1).into_iter() {
            upper_rail.push(b);
        }
        let upper_head = reachable_from(&upper_rail, bw, bh, head, WALKER_RADIUS + 3.0, STEP);
        if !rooms_reachable(upper_plan, &upper_head) {
            continue;
        }
        return Some(Stair { i: c.i, j: c.j, w: c.w, h: c.h, lo: c.lo, hi: c.hi });
    }
    None
}

