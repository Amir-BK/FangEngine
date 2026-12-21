// houserooms - the rooms, doors and floors of a house plan. Ports these of ZombieGame's public/floorplan.js:
//   houseSkeleton, roomFreeSquare, allWideEnough, shuffled, carveBathroom, narrowHall, buildHouseFloor, planUpperFloor,
//   reserveHallFlight, roomPartsHaveDoors, planRooms, splitGroup, components, moduleUnits, fineGrid, roomGrid,
//   edgeCells, doorRuns, makeDoor, runDoor, roomLinks, frontDoor, programDoors, loopAllowed;
// and of room-program.js: programTree, doorAllowed, carveCandidates, validateProgram (residential parts only; it returns
// whether any violation was found, which is all the planner uses).
// Left out (never reached for a house): backDoor (its preference is null for residential), the cabin cases, the program
// option of planDoors, the `home` callback (it is always true for a house: every inner door is HOME_DOOR_W = 2), swing flags.
//
// Units are cells of the fine grid: a unit is UNIT = 6 cells, a module MODULE = 12 cells. A plan's cw, ch are 12 x modules.
// Grids hold -1 for JS null. Out of range reads give -2 (JS undefined), where the original tests `=== undefined`.
// Every list keeps the order the original builds it in: the unit order of a room decides roomFreeSquare's dynamic programme,
// so the units are never re-sorted except where the original sorts them.
// std only, no closures.

use crate::housewfc::HouseRng;

pub const LIVING: u8 = 0;
pub const KITCHEN: u8 = 1;
pub const BEDROOM: u8 = 2;
pub const HALL: u8 = 3;
pub const BATHROOM: u8 = 4;

pub const MODULE: i32 = 12;
pub const UNIT: i32 = 6;
pub const MIN_FREE: i32 = 5;
pub const DOOR_RUN_MIN: i32 = 3;
pub const DOOR_W: i32 = 4;
pub const HOME_DOOR_W: i32 = 2;
// DOOR_OFF = 1 + floor((MODULE - 1 - DOOR_W) / 2)
pub const DOOR_OFF: i32 = 4;

pub const KIND_FRONT: u8 = 0;
pub const KIND_INNER: u8 = 1;

pub fn type_name(t: u8) -> &'static str {
    match t {
        LIVING => "living",
        KITCHEN => "kitchen",
        BEDROOM => "bedroom",
        HALL => "hall",
        _ => "bathroom",
    }
}

#[derive(Clone)]
pub struct Room {
    pub id: i32,
    pub typ: u8,
    pub modules: Vec<(i32, i32)>,
    pub units: Vec<(i32, i32)>,
    pub half: bool,
}

#[derive(Clone, Copy)]
pub struct Door {
    pub kind: u8,
    pub a: i32,
    pub b: i32, // -1 for the front door (JS null)
    pub cell_x: i32,
    pub cell_y: i32,
    pub rotation: i32,
    pub w: i32,
}

// One straight run of door cells on one line of the fine grid. orient 0 is 'h' (runs along x), 1 is 'v'.
#[derive(Clone, Copy)]
pub struct Run {
    pub orient: u8,
    pub line: i32,
    pub start: i32,
    pub len: i32,
}

#[derive(Clone)]
pub struct PairRuns {
    pub lo: i32,
    pub hi: i32,
    pub runs: Vec<Run>,
}

#[derive(Clone, Copy)]
pub struct Cut {
    pub cell_x: i32,
    pub cell_y: i32,
    pub rotation: i32,
    pub w: i32,
}

#[derive(Clone)]
pub struct Plan {
    pub mw: i32,
    pub mh: i32,
    pub cw: i32,
    pub ch: i32,
    pub fw: i32,
    pub fh: i32,
    pub modules: Vec<Vec<u8>>,
    pub rooms: Vec<Room>,
    pub room_of: Vec<Vec<i32>>,
    pub fine_of: Vec<Vec<i32>>,
    pub doors: Vec<Door>,
    pub floor: i32,
    pub runs: Vec<PairRuns>, // houseDoorRuns: the door runs of the fine grid this floor was built on
    pub upper: Vec<Plan>,
    pub fallback: bool,
    pub restarts: i32, // -1 for the fallback plan
    pub floors: i32,
}

// The build context of one floor (buildHouseFloor's ctx).
#[derive(Clone, Copy)]
pub struct Ctx {
    pub family: bool,
    pub floors: i32,
    pub floor: i32,
    pub side: i32,
    pub bay: i32,
    pub max_baths: i32,
}

// grid[j][i] or -2 when outside the grid (JS undefined).
pub fn at(grid: &Vec<Vec<i32>>, i: i32, j: i32) -> i32 {
    if j < 0 || i < 0 || (j as usize) >= grid.len() {
        return -2;
    }
    let row = &grid[j as usize];
    if (i as usize) >= row.len() {
        return -2;
    }
    row[i as usize]
}

pub fn room_by_id(rooms: &Vec<Room>, id: i32) -> Option<&Room> {
    if id < 0 {
        return None;
    }
    rooms.get(id as usize)
}

pub fn type_of(rooms: &Vec<Room>, id: i32) -> i32 {
    match room_by_id(rooms, id) {
        Some(r) => r.typ as i32,
        None => -1,
    }
}

fn module_units(mx: i32, my: i32) -> Vec<(i32, i32)> {
    vec![(2 * mx, 2 * my), (2 * mx + 1, 2 * my), (2 * mx, 2 * my + 1), (2 * mx + 1, 2 * my + 1)]
}

pub fn fine_grid(rooms: &Vec<Room>, fw: i32, fh: i32) -> Vec<Vec<i32>> {
    let mut grid: Vec<Vec<i32>> = vec![vec![-1; fw as usize]; fh as usize];
    for room in rooms.iter() {
        for &(fx, fy) in room.units.iter() {
            grid[fy as usize][fx as usize] = room.id;
        }
    }
    grid
}

pub fn room_grid(rooms: &Vec<Room>, mw: i32, mh: i32) -> Vec<Vec<i32>> {
    let mut grid: Vec<Vec<i32>> = vec![vec![-1; mw as usize]; mh as usize];
    for room in rooms.iter() {
        for &(mx, my) in room.modules.iter() {
            grid[my as usize][mx as usize] = room.id;
        }
    }
    grid
}

// components(cells) of splitGroup: depth-first, pushing right, left, down, up; the component keeps its pop order.
fn components(cells: &Vec<(i32, i32)>) -> Vec<Vec<(i32, i32)>> {
    let mut visited: Vec<bool> = vec![false; cells.len()];
    let mut result: Vec<Vec<(i32, i32)>> = Vec::new();
    for s in 0..cells.len() {
        if visited[s] {
            continue;
        }
        let mut component: Vec<(i32, i32)> = Vec::new();
        let mut stack: Vec<(i32, i32)> = vec![cells[s]];
        while let Some((x, y)) = stack.pop() {
            let mut found: i32 = -1;
            for k in 0..cells.len() {
                if cells[k] == (x, y) {
                    found = k as i32;
                    break;
                }
            }
            if found < 0 || visited[found as usize] {
                continue;
            }
            visited[found as usize] = true;
            component.push((x, y));
            stack.push((x + 1, y));
            stack.push((x - 1, y));
            stack.push((x, y + 1));
            stack.push((x, y - 1));
        }
        if component.len() > 0 {
            result.push(component);
        }
    }
    result
}

// Sorted distinct values, ascending (the original's [...new Set(values)].sort((a, b) => a - b)).
fn sorted_distinct(values: &Vec<i32>) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::new();
    for &v in values.iter() {
        if !out.contains(&v) {
            out.push(v);
        }
    }
    let mut k = 1;
    while k < out.len() {
        let mut m = k;
        while m > 0 && out[m - 1] > out[m] {
            out.swap(m - 1, m);
            m -= 1;
        }
        k += 1;
    }
    out
}

fn split_group(cells: &Vec<(i32, i32)>, max: i32) -> Vec<Vec<(i32, i32)>> {
    if (cells.len() as i32) <= max {
        return vec![cells.clone()];
    }
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    for &(x, y) in cells.iter() {
        if x < min_x {
            min_x = x;
        }
        if x > max_x {
            max_x = x;
        }
        if y < min_y {
            min_y = y;
        }
        if y > max_y {
            max_y = y;
        }
    }
    let width = max_x - min_x + 1;
    let height = max_y - min_y + 1;
    let axis = if width >= height { 0 } else { 1 };
    let mut coords: Vec<i32> = Vec::new();
    for &(x, y) in cells.iter() {
        coords.push(if axis == 0 { x } else { y });
    }
    let values = sorted_distinct(&coords);
    let split_value = values[values.len() / 2];
    let mut left: Vec<(i32, i32)> = Vec::new();
    let mut right: Vec<(i32, i32)> = Vec::new();
    for &(x, y) in cells.iter() {
        let v = if axis == 0 { x } else { y };
        if v < split_value {
            left.push((x, y));
        } else {
            right.push((x, y));
        }
    }
    let mut result: Vec<Vec<(i32, i32)>> = Vec::new();
    let groups = [left, right];
    for g in 0..2 {
        let group = &groups[g];
        if group.len() == 0 {
            continue;
        }
        let comps = components(group);
        for comp in comps.iter() {
            let parts = split_group(comp, max);
            for p in parts.into_iter() {
                result.push(p);
            }
        }
    }
    result
}

// planRooms(modules, designation): one room per connected group of one module type, split to the room's maximum size.
// `bedroom_max` overrides the bedroom maximum (2 on upper floors); -1 for none.
pub fn plan_rooms(modules: &Vec<Vec<u8>>, bedroom_max: i32) -> Vec<Room> {
    let mh = modules.len() as i32;
    let mw = modules[0].len() as i32;
    let mut visited: Vec<Vec<bool>> = vec![vec![false; mw as usize]; mh as usize];
    let mut rooms: Vec<Room> = Vec::new();
    let mut next_id: i32 = 0;
    for my in 0..mh {
        for mx in 0..mw {
            if visited[my as usize][mx as usize] {
                continue;
            }
            let typ = modules[my as usize][mx as usize];
            let max_modules = if typ == BEDROOM && bedroom_max >= 0 {
                bedroom_max
            } else if typ == LIVING {
                2
            } else if typ == HALL {
                3
            } else {
                1
            };
            let mut stack: Vec<(i32, i32)> = vec![(mx, my)];
            let mut group: Vec<(i32, i32)> = Vec::new();
            while let Some((x, y)) = stack.pop() {
                if y < 0 || y >= mh || x < 0 || x >= mw || visited[y as usize][x as usize] || modules[y as usize][x as usize] != typ {
                    continue;
                }
                visited[y as usize][x as usize] = true;
                group.push((x, y));
                stack.push((x + 1, y));
                stack.push((x - 1, y));
                stack.push((x, y + 1));
                stack.push((x, y - 1));
            }
            let pieces = split_group(&group, max_modules);
            for piece in pieces.into_iter() {
                let mut units: Vec<(i32, i32)> = Vec::new();
                for &(px, py) in piece.iter() {
                    for u in module_units(px, py).into_iter() {
                        units.push(u);
                    }
                }
                rooms.push(Room { id: next_id, typ, modules: piece, units, half: false });
                next_id += 1;
            }
        }
    }
    rooms
}

// roomFreeSquare: the side of the largest square of free floor in a room (its squares minus the wall cells), by the original's
// dynamic programme over the room's units in their stored order.
pub fn room_free_square(plan: &Plan, room: &Room) -> i32 {
    let u = UNIT;
    let fine = &plan.fine_of;
    let mut x0 = i32::MAX;
    let mut y0 = i32::MAX;
    let mut x1 = -1;
    let mut y1 = -1;
    for &(fx, fy) in room.units.iter() {
        if fx < x0 {
            x0 = fx;
        }
        if fy < y0 {
            y0 = fy;
        }
        if fx > x1 {
            x1 = fx;
        }
        if fy > y1 {
            y1 = fy;
        }
    }
    let w = (x1 - x0 + 1) * u;
    let h = (y1 - y0 + 1) * u;
    let mut dp: Vec<i32> = vec![0; (w * h) as usize];
    let mut best = 0;
    for &(fx, fy) in room.units.iter() {
        for b in 0..u {
            for a in 0..u {
                let x = fx * u + a;
                let y = fy * u + b;
                let wall = x == plan.cw - 1
                    || y == plan.ch - 1
                    || (a == 0 && (fx == 0 || fine[fy as usize][(fx - 1) as usize] != room.id))
                    || (b == 0 && (fy == 0 || fine[(fy - 1) as usize][fx as usize] != room.id))
                    || (a == u - 1 && fx + 1 < plan.fw && fine[fy as usize][(fx + 1) as usize] == -1)
                    || (b == u - 1 && fy + 1 < plan.fh && fine[(fy + 1) as usize][fx as usize] == -1);
                if wall {
                    continue;
                }
                let i = x - x0 * u;
                let j = y - y0 * u;
                let left = if i > 0 { dp[(j * w + i - 1) as usize] } else { 0 };
                let up = if j > 0 { dp[((j - 1) * w + i) as usize] } else { 0 };
                let diag = if i > 0 && j > 0 { dp[((j - 1) * w + i - 1) as usize] } else { 0 };
                let mut m = left;
                if up < m {
                    m = up;
                }
                if diag < m {
                    m = diag;
                }
                let side = 1 + m;
                dp[(j * w + i) as usize] = side;
                if side > best {
                    best = side;
                }
            }
        }
    }
    best
}

pub fn all_wide_enough(plan: &Plan) -> bool {
    for room in plan.rooms.iter() {
        if room_free_square(plan, room) < MIN_FREE {
            return false;
        }
    }
    true
}

// roomLinks: the distinct pairs (lo, hi) of rooms that touch on the grid, sorted by lo then hi.
pub fn room_links(fine: &Vec<Vec<i32>>, fw: i32, fh: i32) -> Vec<(i32, i32)> {
    let mut links: Vec<(i32, i32)> = Vec::new();
    for y in 0..fh {
        for x in 0..fw {
            let current = fine[y as usize][x as usize];
            if current == -1 {
                continue;
            }
            if x + 1 < fw {
                let right = fine[y as usize][(x + 1) as usize];
                if right != -1 && right != current {
                    push_pair(&mut links, current.min(right), current.max(right));
                }
            }
            if y + 1 < fh {
                let down = fine[(y + 1) as usize][x as usize];
                if down != -1 && down != current {
                    push_pair(&mut links, current.min(down), current.max(down));
                }
            }
        }
    }
    let mut k = 1;
    while k < links.len() {
        let mut m = k;
        while m > 0 && (links[m - 1].0 > links[m].0 || (links[m - 1].0 == links[m].0 && links[m - 1].1 > links[m].1)) {
            links.swap(m - 1, m);
            m -= 1;
        }
        k += 1;
    }
    links
}

fn push_pair(list: &mut Vec<(i32, i32)>, a: i32, b: i32) {
    for p in list.iter() {
        if p.0 == a && p.1 == b {
            return;
        }
    }
    list.push((a, b));
}

// edgeCells + doorRuns: the runs of open wall cells between each pair of rooms, grouped by pair (in order of first appearance)
// and sorted by orientation ('h' before 'v'), then line, then start.
pub fn door_runs(fine: &Vec<Vec<i32>>, mw: i32, mh: i32, unit: i32) -> Vec<PairRuns> {
    // buckets: (lo, hi, orient, line, coords) in order of first appearance
    let mut buckets: Vec<(i32, i32, u8, i32, Vec<i32>)> = Vec::new();
    for my in 0..mh {
        for mx in 0..mw {
            let a0 = fine[my as usize][mx as usize];
            if a0 == -1 {
                continue;
            }
            if mx < mw - 1 && fine[my as usize][(mx + 1) as usize] != -1 && a0 != fine[my as usize][(mx + 1) as usize] {
                let a = a0;
                let b = fine[my as usize][(mx + 1) as usize];
                let x = unit * (mx + 1);
                for o in 0..unit {
                    let y = unit * my + o;
                    let open = !(o == 0 && (my == 0 || at(fine, mx, my - 1) != a || at(fine, mx + 1, my - 1) != b))
                        && !(o == unit - 1 && (my == mh - 1 || at(fine, mx, my + 1) < 0 || at(fine, mx + 1, my + 1) < 0));
                    if open {
                        bucket_add(&mut buckets, a.min(b), a.max(b), 1, x, y);
                    }
                }
            }
            if my < mh - 1 && fine[(my + 1) as usize][mx as usize] != -1 && a0 != fine[(my + 1) as usize][mx as usize] {
                let a = a0;
                let b = fine[(my + 1) as usize][mx as usize];
                let y = unit * (my + 1);
                for o in 0..unit {
                    let x = unit * mx + o;
                    let open = !(o == 0 && (mx == 0 || at(fine, mx - 1, my) != a || at(fine, mx - 1, my + 1) != b))
                        && !(o == unit - 1 && (mx == mw - 1 || at(fine, mx + 1, my) < 0 || at(fine, mx + 1, my + 1) < 0));
                    if open {
                        bucket_add(&mut buckets, a.min(b), a.max(b), 0, y, x);
                    }
                }
            }
        }
    }
    let mut runs: Vec<PairRuns> = Vec::new();
    for bucket in buckets.iter_mut() {
        // sort the coords ascending (insertion sort)
        let coords = &mut bucket.4;
        let mut k = 1;
        while k < coords.len() {
            let mut m = k;
            while m > 0 && coords[m - 1] > coords[m] {
                coords.swap(m - 1, m);
                m -= 1;
            }
            k += 1;
        }
        let mut pair_idx = usize::MAX;
        for (q, p) in runs.iter().enumerate() {
            if p.lo == bucket.0 && p.hi == bucket.1 {
                pair_idx = q;
                break;
            }
        }
        if pair_idx == usize::MAX {
            runs.push(PairRuns { lo: bucket.0, hi: bucket.1, runs: Vec::new() });
            pair_idx = runs.len() - 1;
        }
        let n = coords.len();
        let mut start = coords[0];
        let mut prev = coords[0];
        for i in 1..=n {
            if i < n && coords[i] == prev + 1 {
                prev = coords[i];
                continue;
            }
            runs[pair_idx].runs.push(Run { orient: bucket.2, line: bucket.3, start, len: prev - start + 1 });
            if i < n {
                start = coords[i];
                prev = coords[i];
            }
        }
    }
    for p in runs.iter_mut() {
        // sort by orient, line, start (insertion sort; the keys are distinct)
        let r = &mut p.runs;
        let mut k = 1;
        while k < r.len() {
            let mut m = k;
            while m > 0 && run_after(&r[m - 1], &r[m]) {
                r.swap(m - 1, m);
                m -= 1;
            }
            k += 1;
        }
    }
    runs
}

// Adds one cell of a door run to its (pair, orientation, line) bucket, in order of first appearance.
fn bucket_add(buckets: &mut Vec<(i32, i32, u8, i32, Vec<i32>)>, lo: i32, hi: i32, orient: u8, line: i32, coord: i32) {
    let mut found = usize::MAX;
    for (k, b) in buckets.iter().enumerate() {
        if b.0 == lo && b.1 == hi && b.2 == orient && b.3 == line {
            found = k;
            break;
        }
    }
    if found == usize::MAX {
        buckets.push((lo, hi, orient, line, vec![coord]));
    } else {
        buckets[found].4.push(coord);
    }
}

fn run_after(a: &Run, b: &Run) -> bool {
    if a.orient != b.orient {
        return a.orient > b.orient;
    }
    if a.line != b.line {
        return a.line > b.line;
    }
    a.start > b.start
}

pub fn find_runs(runs: &Vec<PairRuns>, lo: i32, hi: i32) -> Option<&Vec<Run>> {
    for p in runs.iter() {
        if p.lo == lo && p.hi == hi {
            return Some(&p.runs);
        }
    }
    None
}

// makeDoor: the door of a run, centred on it (a run shorter than `want` takes a 2-cell door).
fn make_door(run: &Run, want: i32) -> Cut {
    let w = if run.len >= want { want } else { 2 };
    let s = run.start + (run.len - w).div_euclid(2);
    if run.orient == 0 {
        Cut { cell_x: s, cell_y: run.line, rotation: 0, w }
    } else {
        Cut { cell_x: run.line, cell_y: s, rotation: 1, w }
    }
}

// runDoor: the longest run of at least `min` cells, its door; the first of the longest wins.
fn run_door(runs: Option<&Vec<Run>>, min: i32, want: i32) -> Option<Cut> {
    let list = runs?;
    let mut best: Option<Run> = None;
    let mut best_len = -1;
    for run in list.iter() {
        if run.len >= min && run.len > best_len {
            best_len = run.len;
            best = Some(*run);
        }
    }
    match best {
        Some(r) => Some(make_door(&r, want)),
        None => None,
    }
}

fn door_allowed(a: u8, b: u8) -> bool {
    if a == BEDROOM && b == BEDROOM {
        return false;
    }
    if (a == BATHROOM && b == KITCHEN) || (a == KITCHEN && b == BATHROOM) {
        return false;
    }
    true
}

fn is_public(t: u8) -> bool {
    t == HALL || t == LIVING || t == KITCHEN
}

fn is_private(t: u8) -> bool {
    t == BEDROOM || t == BATHROOM
}

// shuffle(arr): the Fisher-Yates walk of the original, one draw per position from the end.
fn shuffle_list(list: &mut Vec<i32>, rng: &mut HouseRng) {
    let mut i = list.len() as i32 - 1;
    while i > 0 {
        let j = (rng.next() * ((i + 1) as f64)).floor() as usize;
        list.swap(i as usize, j);
        i -= 1;
    }
}

// programTree(types, links, entry, rng): a spanning tree of the rooms from the entry, public rooms first, then the private rooms.
// Returns the tree's (parent, child) pairs, or None when a room cannot be reached.
pub fn program_tree(rooms: &Vec<Room>, links: &Vec<(i32, i32)>, entry: i32, rng: &mut HouseRng) -> Option<Vec<(i32, i32)>> {
    let n = rooms.len();
    let mut adj: Vec<Vec<i32>> = vec![Vec::new(); n];
    for &(a, b) in links.iter() {
        let ta = type_of(rooms, a);
        let tb = type_of(rooms, b);
        if ta < 0 || tb < 0 {
            continue;
        }
        if !door_allowed(ta as u8, tb as u8) {
            continue;
        }
        adj[a as usize].push(b);
        adj[b as usize].push(a);
    }
    for list in adj.iter_mut() {
        let mut k = 1;
        while k < list.len() {
            let mut m = k;
            while m > 0 && list[m - 1] > list[m] {
                list.swap(m - 1, m);
                m -= 1;
            }
            k += 1;
        }
    }
    let mut visited: Vec<bool> = vec![false; n];
    let mut tree: Vec<(i32, i32)> = Vec::new();
    let mut queue: Vec<i32> = vec![entry];
    visited[entry as usize] = true;
    let mut head = 0;
    while head < queue.len() {
        let current = queue[head];
        head += 1;
        let mut halls: Vec<i32> = Vec::new();
        let mut livings: Vec<i32> = Vec::new();
        let mut others: Vec<i32> = Vec::new();
        for &nb in adj[current as usize].iter() {
            if !is_public(rooms[nb as usize].typ) {
                continue;
            }
            let t = rooms[nb as usize].typ;
            if t == HALL {
                halls.push(nb);
            } else if t == LIVING {
                livings.push(nb);
            } else {
                others.push(nb);
            }
        }
        shuffle_list(&mut halls, rng);
        shuffle_list(&mut livings, rng);
        shuffle_list(&mut others, rng);
        let mut shuffled: Vec<i32> = Vec::new();
        shuffled.extend(halls.iter());
        shuffled.extend(livings.iter());
        shuffled.extend(others.iter());
        for &next in shuffled.iter() {
            if !visited[next as usize] {
                visited[next as usize] = true;
                queue.push(next);
                tree.push((current, next));
            }
        }
    }
    for room in rooms.iter() {
        if !is_private(room.typ) || room.id == entry {
            continue;
        }
        let p = room.id;
        let mut halls: Vec<i32> = Vec::new();
        let mut livings: Vec<i32> = Vec::new();
        for &nb in adj[p as usize].iter() {
            if !visited[nb as usize] || !is_public(rooms[nb as usize].typ) {
                continue;
            }
            if rooms[nb as usize].typ == HALL {
                halls.push(nb);
            } else if rooms[nb as usize].typ == LIVING {
                livings.push(nb);
            }
        }
        let pool = if halls.len() > 0 { halls } else { livings };
        if pool.len() == 0 {
            return None;
        }
        let pick = (rng.next() * (pool.len() as f64)).floor() as usize;
        let chosen = pool[pick];
        tree.push((chosen, p));
        visited[p as usize] = true;
    }
    for room in rooms.iter() {
        if !visited[room.id as usize] {
            return None;
        }
    }
    Some(tree)
}

// carveCandidates(fineOf, typeOf, mw, mh, donorTypes, hubTypes): the halves of a whole module that a donor room can give up.
// A half is (module, which half, its two units, the donor's id). The original's order: rows but the last, then columns, then l r t b.
pub struct Cand {
    pub units: Vec<(i32, i32)>,
    pub donor: i32,
}

pub fn carve_candidates(rooms: &Vec<Room>, fine: &Vec<Vec<i32>>, mw: i32, mh: i32, donor_types: &[u8], hub_types: &[u8]) -> Vec<Cand> {
    let mut out: Vec<Cand> = Vec::new();
    let fw = 2 * mw;
    let fh = 2 * mh;
    for my in 0..(mh - 1) {
        for mx in 0..mw {
            let units4 = module_units(mx, my);
            let room_id = fine[units4[0].1 as usize][units4[0].0 as usize];
            if room_id == -1 {
                continue;
            }
            let rt = type_of(rooms, room_id);
            let mut donor_ok = false;
            for &d in donor_types.iter() {
                if rt == d as i32 {
                    donor_ok = true;
                }
            }
            if !donor_ok {
                continue;
            }
            let mut same = true;
            for &(fx, fy) in units4.iter() {
                if fine[fy as usize][fx as usize] != room_id {
                    same = false;
                }
            }
            if !same {
                continue;
            }
            let x = 2 * mx;
            let y = 2 * my;
            let halves: [[(i32, i32); 2]; 4] = [
                [(x, y), (x, y + 1)],         // l
                [(x + 1, y), (x + 1, y + 1)], // r
                [(x, y), (x + 1, y)],         // t
                [(x, y + 1), (x + 1, y + 1)], // b
            ];
            for hc in halves.iter() {
                let mut valid = false;
                for &(ux, uy) in hc.iter() {
                    let nbs: [(i32, i32); 4] = [(ux - 1, uy), (ux + 1, uy), (ux, uy - 1), (ux, uy + 1)];
                    for &(nx, ny) in nbs.iter() {
                        if nx < 0 || nx >= fw || ny < 0 || ny >= fh {
                            continue;
                        }
                        let id = fine[ny as usize][nx as usize];
                        if id == room_id {
                            continue;
                        }
                        let t = type_of(rooms, id);
                        let mut hub_ok = false;
                        for &h in hub_types.iter() {
                            if t == h as i32 {
                                hub_ok = true;
                            }
                        }
                        if hub_ok {
                            valid = true;
                            break;
                        }
                    }
                    if valid {
                        break;
                    }
                }
                if valid {
                    out.push(Cand { units: vec![hc[0], hc[1]], donor: room_id });
                }
            }
        }
    }
    out
}

// carveBathroom(plan, rng, entry): cut half a module off a bedroom or kitchen into a bathroom that opens onto a hall or living
// room. Returns the new plan, or None when no candidate keeps both rooms wide enough and every room reachable.
pub fn carve_bathroom(plan: &Plan, rng: &mut HouseRng, entry: i32) -> Option<Plan> {
    let found = carve_candidates(&plan.rooms, &plan.fine_of, plan.mw, plan.mh, &[BEDROOM, KITCHEN], &[HALL, LIVING]);
    // shuffled(found, rng): a Fisher-Yates walk over the candidates
    let mut order: Vec<usize> = (0..found.len()).collect();
    let mut i = order.len() as i32 - 1;
    while i > 0 {
        let j = (rng.next() * ((i + 1) as f64)).floor() as usize;
        order.swap(i as usize, j);
        i -= 1;
    }
    // stable sort: bedroom donors first
    let mut key: Vec<i32> = Vec::new();
    for &k in order.iter() {
        key.push(if type_of(&plan.rooms, found[k].donor) == BEDROOM as i32 { 0 } else { 1 });
    }
    let mut k = 1;
    while k < order.len() {
        let mut m = k;
        while m > 0 && key[m - 1] > key[m] {
            key.swap(m - 1, m);
            order.swap(m - 1, m);
            m -= 1;
        }
        k += 1;
    }
    for &ci in order.iter() {
        let c = &found[ci];
        let id = plan.rooms.len() as i32;
        let mut rooms: Vec<Room> = Vec::new();
        for r in plan.rooms.iter() {
            if r.id == c.donor {
                let mut nr = r.clone();
                let mut kept: Vec<(i32, i32)> = Vec::new();
                for u in r.units.iter() {
                    if !c.units.contains(u) {
                        kept.push(*u);
                    }
                }
                nr.units = kept;
                rooms.push(nr);
            } else {
                rooms.push(r.clone());
            }
        }
        rooms.push(Room { id, typ: BATHROOM, modules: Vec::new(), units: c.units.clone(), half: true });
        let fine = fine_grid(&rooms, plan.fw, plan.fh);
        let trial = Plan { rooms: rooms.clone(), fine_of: fine.clone(), ..plan.clone() };
        if room_free_square(&trial, &rooms[c.donor as usize]) < MIN_FREE || room_free_square(&trial, &rooms[id as usize]) < MIN_FREE {
            continue;
        }
        let links = room_links(&fine, plan.fw, plan.fh);
        let mut constant = HouseRng::fixed();
        if program_tree(&rooms, &links, entry, &mut constant).is_none() {
            continue;
        }
        return Some(trial);
    }
    None
}

// narrowHall(rooms, mw, mh, side, bay): the hall spine is one unit wide: the kept half stays hall, the other half joins the room
// beside it. Returns Some(vertical) or None (no hall, or a unit with nothing beside it to join).
pub fn narrow_hall(rooms: &mut Vec<Room>, mw: i32, mh: i32, side: i32, bay: i32) -> Option<bool> {
    let mut hall_idx = usize::MAX;
    for (k, r) in rooms.iter().enumerate() {
        if r.typ == HALL {
            hall_idx = k;
            break;
        }
    }
    if hall_idx == usize::MAX || mw < 2 {
        return None;
    }
    let vertical = mw >= 3;
    let fine = fine_grid(rooms, 2 * mw, 2 * mh);
    let hall_id = rooms[hall_idx].id;
    let hall_units = rooms[hall_idx].units.clone();
    let mut kept: Vec<(i32, i32)> = Vec::new();
    let mut given: Vec<(i32, (i32, i32))> = Vec::new();
    for &(fx, fy) in hall_units.iter() {
        let k = if vertical { fx % 2 } else { fy % 2 };
        let along = if vertical { fy } else { fx };
        if k == side || along == bay || along == bay + 1 {
            kept.push((fx, fy));
            continue;
        }
        let nx = if vertical { fx + if side == 0 { 1 } else { -1 } } else { fx };
        let ny = if vertical { fy } else { fy + if side == 0 { 1 } else { -1 } };
        let to = at(&fine, nx, ny);
        if to == -2 || to == -1 || to == hall_id {
            return None;
        }
        given.push((to, (fx, fy)));
    }
    rooms[hall_idx].units = kept;
    for &(to, u) in given.iter() {
        for r in rooms.iter_mut() {
            if r.id == to {
                r.units.push(u);
            }
        }
    }
    let mut done: Vec<i32> = Vec::new();
    for &(to, _) in given.iter() {
        if done.contains(&to) {
            continue;
        }
        done.push(to);
        for r in rooms.iter_mut() {
            if r.id == to {
                // sort by y, then x (insertion sort)
                let u = &mut r.units;
                let mut k = 1;
                while k < u.len() {
                    let mut m = k;
                    while m > 0 && (u[m - 1].1 > u[m].1 || (u[m - 1].1 == u[m].1 && u[m - 1].0 > u[m].0)) {
                        u.swap(m - 1, m);
                        m -= 1;
                    }
                    k += 1;
                }
            }
        }
    }
    Some(vertical)
}

// The plan of one floor before doors and carving: rooms, the grids, no doors (houseSkeleton).
pub fn skeleton(modules: &Vec<Vec<u8>>, rooms: &Vec<Room>, floor: i32) -> Plan {
    let mh = modules.len() as i32;
    let mw = modules[0].len() as i32;
    Plan {
        mw,
        mh,
        cw: MODULE * mw,
        ch: MODULE * mh,
        fw: 2 * mw,
        fh: 2 * mh,
        modules: modules.clone(),
        rooms: rooms.clone(),
        room_of: room_grid(rooms, mw, mh),
        fine_of: fine_grid(rooms, 2 * mw, 2 * mh),
        doors: Vec::new(),
        floor,
        runs: Vec::new(),
        upper: Vec::new(),
        fallback: false,
        restarts: -1,
        floors: 1,
    }
}

// frontDoor(mw, mh, room)
pub fn front_door(mw: i32, mh: i32, room: i32) -> Door {
    Door {
        kind: KIND_FRONT,
        a: room,
        b: -1,
        cell_x: MODULE * ((mw - 1) / 2) + DOOR_OFF,
        cell_y: MODULE * mh - 1,
        rotation: 0,
        w: DOOR_W,
    }
}

// loopAllowed(ta, tb): a loop door is allowed and never joins a private room to anything but a hall or living room.
fn loop_allowed(ta: u8, tb: u8) -> bool {
    if !door_allowed(ta, tb) {
        return false;
    }
    let pairs = [(ta, tb), (tb, ta)];
    for &(p, q) in pairs.iter() {
        if is_private(p) && !(q == HALL || q == LIVING) && !is_private(q) {
            return false;
        }
    }
    true
}

// programDoors(rooms, fine, runs, links, entry, rng, mw, mh, front, home = always): the front door (if any), a door along each
// tree edge (a 2-cell door: a house door is always HOME_DOOR_W), then each other link with a 1 in 5 chance.
fn program_doors(plan: &Plan, entry: i32, rng: &mut HouseRng, front: bool) -> Option<Vec<Door>> {
    let links = room_links(&plan.fine_of, plan.fw, plan.fh);
    let tree = program_tree(&plan.rooms, &links, entry, rng)?;
    let mut doors: Vec<Door> = Vec::new();
    if front {
        doors.push(front_door(plan.mw, plan.mh, entry));
    }
    let mut in_tree: Vec<(i32, i32)> = Vec::new();
    for &(a, b) in tree.iter() {
        let lo = a.min(b);
        let hi = a.max(b);
        in_tree.push((lo, hi));
        let runs = find_runs(&plan.runs, lo, hi);
        let d = match run_door(runs, DOOR_RUN_MIN, HOME_DOOR_W) {
            Some(c) => c,
            None => run_door(runs, 2, 2)?,
        };
        doors.push(Door { kind: KIND_INNER, a, b, cell_x: d.cell_x, cell_y: d.cell_y, rotation: d.rotation, w: d.w });
    }
    for &(lo, hi) in links.iter() {
        if in_tree.contains(&(lo, hi)) || !loop_allowed(rooms_type(plan, lo), rooms_type(plan, hi)) {
            continue;
        }
        if rng.next() < 0.2 {
            let runs = find_runs(&plan.runs, lo, hi);
            if let Some(d) = run_door(runs, DOOR_RUN_MIN, HOME_DOOR_W) {
                doors.push(Door { kind: KIND_INNER, a: lo, b: hi, cell_x: d.cell_x, cell_y: d.cell_y, rotation: d.rotation, w: d.w });
            }
        }
    }
    Some(doors)
}

fn rooms_type(plan: &Plan, id: i32) -> u8 {
    plan.rooms[id as usize].typ
}


// buildHouseFloor(modules, rng, ctx): one floor, its rooms, bathrooms and doors. None means "re-roll".
pub fn build_house_floor(modules: &Vec<Vec<u8>>, rng: &mut HouseRng, ctx: &Ctx) -> Option<Plan> {
    let mw = modules[0].len() as i32;
    let mh = modules.len() as i32;
    let bedroom_max = if ctx.floor > 0 { 2 } else { -1 };
    let mut rooms = plan_rooms(modules, bedroom_max);
    let narrow = narrow_hall(&mut rooms, mw, mh, ctx.side, ctx.bay);
    let mut plan = skeleton(modules, &rooms, ctx.floor);
    let front_x = (mw - 1) / 2;
    let front_hall = match narrow {
        Some(v) => v && modules[(mh - 1) as usize][front_x as usize] == HALL,
        None => false,
    };
    let entry: i32 = if ctx.floor > 0 {
        let mut e = -1;
        for r in plan.rooms.iter() {
            if r.typ == HALL {
                e = r.id;
                break;
            }
        }
        if e < 0 {
            return None;
        }
        e
    } else {
        plan.fine_of[(2 * mh - 1) as usize][(2 * front_x + if front_hall { ctx.side } else { 0 }) as usize]
    };
    let bedrooms = plan.rooms.iter().filter(|r| r.typ == BEDROOM).count() as i32;
    let mut baths = if bedrooms == 0 {
        0
    } else if bedrooms >= 3 && rng.next() < 0.5 {
        2
    } else {
        1
    };
    if ctx.max_baths < baths {
        baths = ctx.max_baths;
    }
    for _ in 0..baths {
        plan = carve_bathroom(&plan, rng, entry)?;
    }
    let runs = door_runs(&plan.fine_of, plan.fw, plan.fh, UNIT);
    plan.runs = runs;
    let mut doors = program_doors(&plan, entry, rng, ctx.floor == 0)?;
    if front_hall && ctx.floor == 0 {
        doors[0].cell_x = MODULE * front_x + UNIT * ctx.side + 1;
    }
    plan.doors = doors;
    if !all_wide_enough(&plan) {
        return None;
    }
    let family = if ctx.floor > 0 { true } else { ctx.family };
    let stair_room = if ctx.floor > 0 { entry } else { -1 };
    if validate_program(&plan, family, ctx.floor, ctx.floors, stair_room) {
        return None;
    }
    plan.floors = ctx.floors;
    Some(plan)
}

// planUpperFloor(ground, rng, ctx): the ground hall continues as the landing, every other module is a bedroom, then bathrooms.
pub fn plan_upper_floor(ground: &Plan, rng: &mut HouseRng, ctx: &Ctx) -> Option<Plan> {
    let mut modules: Vec<Vec<u8>> = Vec::new();
    for row in ground.modules.iter() {
        let mut r: Vec<u8> = Vec::new();
        for &t in row.iter() {
            r.push(if t == HALL { HALL } else { BEDROOM });
        }
        modules.push(r);
    }
    let mut ground_baths = 0;
    for r in ground.rooms.iter() {
        if r.typ == BATHROOM {
            ground_baths += 1;
        }
    }
    let max_baths = if 2 - ground_baths > 1 { 2 - ground_baths } else { 1 };
    let c = Ctx { floor: 1, max_baths, ..*ctx };
    build_house_floor(&modules, rng, &c)
}

// validateProgram(plan, type, { floor, floors, stairRoom }) of room-program.js, residential rules. Returns true when any
// violation is found (the original returns a list of messages; the planner only tests whether it is empty).
// stair_room is -1 for none.
pub fn validate_program(plan: &Plan, family: bool, floor: i32, floors: i32, stair_room: i32) -> bool {
    let g = &plan.fine_of;
    let rooms = &plan.rooms;
    let gh = g.len() as i32;
    let gw = g[0].len() as i32;
    let n = rooms.len();
    let mut touch: Vec<(i32, i32)> = Vec::new();
    let mut front_row: Vec<bool> = vec![false; n];
    for y in 0..gh {
        for x in 0..gw {
            let id = g[y as usize][x as usize];
            if id == -1 {
                continue;
            }
            if y == gh - 1 {
                front_row[id as usize] = true;
            }
            let right = if x < gw - 1 { g[y as usize][(x + 1) as usize] } else { -1 };
            let down = if y < gh - 1 { g[(y + 1) as usize][x as usize] } else { -1 };
            if right != -1 && right != id {
                touch.push((id, right));
                touch.push((right, id));
            }
            if down != -1 && down != id {
                touch.push((id, down));
                touch.push((down, id));
            }
        }
    }
    let mut violated = false;
    let front = plan.doors.iter().find(|d| d.kind == KIND_FRONT);
    if floor == 0 {
        if let Some(fd) = front {
            let t = type_of(rooms, fd.a);
            if !(t == HALL as i32 || t == LIVING as i32) {
                violated = true;
            }
        }
    }
    let kitchens = rooms.iter().filter(|r| r.typ == KITCHEN).count() as i32;
    let bathrooms = rooms.iter().filter(|r| r.typ == BATHROOM).count() as i32;
    let want_kitchens = if floor == 0 { 1 } else { 0 };
    if kitchens != want_kitchens {
        violated = true;
    }
    let bedroom_count = rooms.iter().filter(|r| r.typ == BEDROOM).count() as i32;
    if bathrooms > 2 {
        violated = true;
    } else if bedroom_count > 0 && bathrooms == 0 {
        violated = true;
    }
    if family && floors > 1 && floor == 0 && bedroom_count > 1 {
        violated = true;
    }
    for room in rooms.iter() {
        if room.typ != KITCHEN {
            continue;
        }
        let mut public_next = false;
        for &(a, b) in touch.iter() {
            if a == room.id {
                let t = type_of(rooms, b);
                if t == HALL as i32 || t == LIVING as i32 {
                    public_next = true;
                }
            }
        }
        if !public_next {
            violated = true;
            break;
        }
    }
    if floor == 0 {
        for id in 0..n {
            if front_row[id] && is_private(rooms[id].typ) {
                violated = true;
            }
        }
    }
    for d in plan.doors.iter() {
        if d.kind == KIND_INNER {
            let ta = type_of(rooms, d.a);
            let tb = type_of(rooms, d.b);
            if ta == BEDROOM as i32 && tb == BEDROOM as i32 {
                violated = true;
            }
            if (ta == BATHROOM as i32 && tb == KITCHEN as i32) || (ta == KITCHEN as i32 && tb == BATHROOM as i32) {
                violated = true;
            }
        }
    }
    // circulation: a walk over the inner doors from the start room; a room is reached through a door from a public room
    let start: i32 = if floor == 0 && front.is_some() {
        front.unwrap().a
    } else if stair_room >= 0 {
        stair_room
    } else {
        let mut s = -1;
        for r in rooms.iter() {
            if r.typ == HALL {
                s = r.id;
                break;
            }
        }
        if s < 0 {
            for r in rooms.iter() {
                if r.typ == LIVING {
                    s = r.id;
                    break;
                }
            }
        }
        if s < 0 {
            s = rooms[0].id;
        }
        s
    };
    let mut visited: Vec<bool> = vec![false; n];
    let mut queue: Vec<i32> = vec![start];
    visited[start as usize] = true;
    let mut head = 0;
    while head < queue.len() {
        let cur = queue[head];
        head += 1;
        let mut next_ids: Vec<i32> = Vec::new();
        for d in plan.doors.iter() {
            if d.kind != KIND_INNER {
                continue;
            }
            if d.a == cur {
                next_ids.push(d.b);
            } else if d.b == cur {
                next_ids.push(d.a);
            }
        }
        for &nx in next_ids.iter() {
            if nx < 0 || (nx as usize) >= n {
                continue;
            }
            if !visited[nx as usize] {
                visited[nx as usize] = true;
                if !is_private(rooms[nx as usize].typ) {
                    queue.push(nx);
                }
            }
        }
    }
    for room in rooms.iter() {
        if !visited[room.id as usize] {
            violated = true;
        }
    }
    if stair_room >= 0 {
        if stair_room as usize >= n {
            violated = true;
        } else {
            let st = rooms[stair_room as usize].typ;
            let mut any_hall = false;
            for r in rooms.iter() {
                if r.typ == HALL {
                    any_hall = true;
                }
            }
            let type_ok = st == HALL || (st == LIVING && !any_hall);
            if !type_ok {
                violated = true;
            }
        }
    }
    violated
}

// roomPartsHaveDoors(plan): every part of a room (its units joined edge to edge) has a door beside it. Halls are left out.
pub fn room_parts_have_doors(plan: &Plan) -> bool {
    let fine = &plan.fine_of;
    let u = UNIT;
    for room in plan.rooms.iter() {
        if room.typ == HALL {
            continue;
        }
        // the units of this room next to one of its doors (or any door, for a front door: JS adds the room on either side)
        let mut doors_units: Vec<(i32, i32)> = Vec::new();
        for d in plan.doors.iter() {
            for k in 0..d.w {
                for side in [-1i32, 1i32].iter() {
                    let cx = d.cell_x + if d.rotation != 0 { *side } else { k };
                    let cy = d.cell_y + if d.rotation != 0 { k } else { *side };
                    let ux = cx.div_euclid(u);
                    let uy = cy.div_euclid(u);
                    let r = at(fine, ux, uy);
                    if r == -2 {
                        continue;
                    }
                    // the door's units are keyed by the room they lie in (JS doorUnits): this room, next to a door of it
                    if r == room.id && (r == d.a || r == d.b || d.kind != KIND_INNER) && !doors_units.contains(&(ux, uy)) {
                        doors_units.push((ux, uy));
                    }
                }
            }
        }
        // the parts of the room: connected components of its units (edge-joined)
        let units = &room.units;
        let mut part_of: Vec<i32> = vec![-1; units.len()];
        let mut parts = 0;
        for s in 0..units.len() {
            if part_of[s] >= 0 {
                continue;
            }
            let mut stack: Vec<usize> = vec![s];
            part_of[s] = parts;
            while let Some(c) = stack.pop() {
                let (x, y) = units[c];
                for k in 0..units.len() {
                    if part_of[k] >= 0 {
                        continue;
                    }
                    let (ox, oy) = units[k];
                    if (ox - x).abs() + (oy - y).abs() == 1 {
                        part_of[k] = parts;
                        stack.push(k);
                    }
                }
            }
            parts += 1;
        }
        for p in 0..parts {
            let mut has_door = false;
            for k in 0..units.len() {
                if part_of[k] == p && doors_units.contains(&units[k]) {
                    has_door = true;
                }
            }
            if !has_door {
                return false;
            }
        }
    }
    true
}

// reserveHallFlight(floors): slides hall doors along their own run so that a flight of stairs has a clear lane beside a
// continuous wall. `all[0]` is the ground plan, the rest the upper plans. Only doors of hall-connected rooms move.
pub fn reserve_hall_flight(all: &mut Vec<Plan>) {
    let u = UNIT;
    let hall_id = match all[0].rooms.iter().find(|r| r.typ == HALL) {
        Some(r) => r.id,
        None => return,
    };
    let cw = all[0].cw;
    let ch = all[0].ch;
    // the wall cells of every floor
    let mut walls: Vec<Vec<u8>> = Vec::new();
    for p in all.iter() {
        let mut grid: Vec<u8> = vec![0; (p.cw * p.ch) as usize];
        for x in 0..p.cw {
            grid[x as usize] = 1;
            grid[((p.ch - 1) * p.cw + x) as usize] = 1;
        }
        for y in 0..p.ch {
            grid[(y * p.cw) as usize] = 1;
            grid[(y * p.cw + p.cw - 1) as usize] = 1;
        }
        for fy in 0..p.fh {
            for fx in 0..p.fw {
                let room = p.fine_of[fy as usize][fx as usize];
                if fx > 0 && p.fine_of[fy as usize][(fx - 1) as usize] != room {
                    for k in 0..u {
                        grid[((fy * u + k) * p.cw + fx * u) as usize] = 1;
                    }
                }
                if fy > 0 && p.fine_of[(fy - 1) as usize][fx as usize] != room {
                    for k in 0..u {
                        grid[(fy * u * p.cw + fx * u + k) as usize] = 1;
                    }
                }
            }
        }
        walls.push(grid);
    }
    // the hall of the ground plan: its unit extent
    let hall_units = all[0].rooms.iter().find(|r| r.typ == HALL).unwrap().units.clone();
    let mut xmin = i32::MAX;
    let mut xmax = i32::MIN;
    let mut ymin = i32::MAX;
    let mut ymax = i32::MIN;
    for &(x, y) in hall_units.iter() {
        if x * u < xmin {
            xmin = x * u;
        }
        if x * u + u > xmax {
            xmax = x * u + u;
        }
        if y * u < ymin {
            ymin = y * u;
        }
        if y * u + u > ymax {
            ymax = y * u + u;
        }
    }
    // best: (cost, changes); a change is (floor, door, along cellY (true) or cellX, new position)
    let mut best_cost: i32 = -1;
    let mut best_changes: Vec<(usize, usize, bool, i32)> = Vec::new();
    let mut have_best = false;
    let nfloors = all.len();
    'outer: for axis in 0..2 {
        for side in [-1i32, 1i32].iter() {
            let side = *side;
            let w = if axis == 1 { 3 } else { 6 };
            let h = if axis == 1 { 6 } else { 3 };
            let mut i = if xmin > 1 { xmin } else { 1 };
            while i + w <= (if xmax < cw - 1 { xmax } else { cw - 1 }) {
                let mut j = if ymin > 1 { ymin } else { 1 };
                while j + h <= (if ymax < ch - 1 { ymax } else { ch - 1 }) {
                    let zi;
                    let zj;
                    let zw;
                    let zh;
                    if axis == 1 {
                        zi = i;
                        zj = j - 2;
                        zw = w;
                        zh = h + 4;
                    } else {
                        zi = i - 2;
                        zj = j;
                        zw = w + 4;
                        zh = h;
                    }
                    let mut valid = true;
                    if zi < 1 || zj < 1 || zi + zw >= cw || zj + zh >= ch {
                        valid = false;
                    }
                    if valid {
                        if axis == 1 {
                            if zj < 2 || zj + zh > ch - 2 {
                                valid = false;
                            }
                        } else if zi < 2 || zi + zw > cw - 2 {
                            valid = false;
                        }
                    }
                    if !valid {
                        j += 1;
                        continue;
                    }
                    let cross = if axis == 1 { i + if side < 0 { -1 } else { w } } else { j + if side < 0 { -1 } else { h } };
                    // the six cells of the wall line are all wall
                    for k in 0..6 {
                        let idx = if axis == 1 { (j + k) * cw + cross } else { cross * cw + i + k };
                        if !wall_at(&walls[0], idx) {
                            valid = false;
                        }
                    }
                    if !valid {
                        j += 1;
                        continue;
                    }
                    // the three-cell lane on the open side is hall floor of the ground plan, with no wall
                    let lx = if axis == 1 { if side < 0 { i + w } else { i - 3 } } else { i };
                    let ly = if axis == 1 { j } else if side < 0 { j + h } else { j - 3 };
                    let lw = if axis == 1 { 3 } else { w };
                    let lh = if axis == 1 { h } else { 3 };
                    let mut x = lx;
                    while x < lx + lw && valid {
                        let mut y = ly;
                        while y < ly + lh {
                            if x < 0 || y < 0 || x >= cw || y >= ch || at(&all[0].fine_of, x / u, y / u) != hall_id || walls[0][(y * cw + x) as usize] == 1 {
                                valid = false;
                                break;
                            }
                            y += 1;
                        }
                        x += 1;
                    }
                    if !valid {
                        j += 1;
                        continue;
                    }
                    // every floor: the zone is hall floor and clear of walls
                    let mut f = 0;
                    while f < nfloors && valid {
                        let hub = match all[f].rooms.iter().find(|r| r.typ == HALL) {
                            Some(r) => r.id,
                            None => -3,
                        };
                        let mut x = zi;
                        while x < zi + zw && valid {
                            let mut y = zj;
                            while y < zj + zh {
                                if at(&all[f].fine_of, x / u, y / u) != hub || walls[f][(y * cw + x) as usize] == 1 {
                                    valid = false;
                                    break;
                                }
                                y += 1;
                            }
                            x += 1;
                        }
                        f += 1;
                    }
                    if !valid {
                        j += 1;
                        continue;
                    }
                    // the end probe centres need the walker radius clear of perpendicular walls
                    let x0 = zi - if axis == 1 { 0 } else { 1 };
                    let y0 = zj - if axis == 1 { 1 } else { 0 };
                    let x1 = zi + zw + if axis == 1 { 0 } else { 1 };
                    let y1 = zj + zh + if axis == 1 { 1 } else { 0 };
                    let mut f2 = 0;
                    while f2 < nfloors && valid {
                        let mut x = x0;
                        while x < x1 && valid {
                            let mut y = y0;
                            while y < y1 {
                                if wall_at(&walls[f2], y * cw + x) {
                                    valid = false;
                                    break;
                                }
                                y += 1;
                            }
                            x += 1;
                        }
                        f2 += 1;
                    }
                    if !valid {
                        j += 1;
                        continue;
                    }
                    // the doors that the zone overlaps must move along their own run
                    let mut changes: Vec<(usize, usize, bool, i32)> = Vec::new();
                    let mut cost = 0;
                    let mut f3 = 0;
                    while f3 < nfloors && valid {
                        let nd = all[f3].doors.len();
                        let mut di = 0;
                        while di < nd {
                            let d = all[f3].doors[di].clone();
                            let is_y = d.rotation != 0;
                            let old = if is_y { d.cell_y } else { d.cell_x };
                            if !door_overlaps(&zone_of(zi, zj, zw, zh), &d, old) {
                                di += 1;
                                continue;
                            }
                            let inner_hall = d.kind == KIND_INNER && (all[f3].rooms[d.a as usize].typ == HALL || all[f3].rooms[d.b as usize].typ == HALL);
                            if !inner_hall {
                                valid = false;
                                break;
                            }
                            let runs_here = find_runs(&all[f3].runs, d.a.min(d.b), d.a.max(d.b));
                            let mut run_hit: Option<Run> = None;
                            if let Some(list) = runs_here {
                                for r in list.iter() {
                                    let orient_v = r.orient == 1;
                                    let line = if d.rotation != 0 { d.cell_x } else { d.cell_y };
                                    if orient_v == (d.rotation != 0) && r.line == line && old >= r.start && old + d.w <= r.start + r.len {
                                        run_hit = Some(*r);
                                        break;
                                    }
                                }
                            }
                            let mut pos: Option<i32> = None;
                            if let Some(r) = run_hit {
                                let mut q = r.start;
                                while q + d.w <= r.start + r.len {
                                    if !door_overlaps(&zone_of(zi, zj, zw, zh), &d, q) {
                                        match pos {
                                            None => pos = Some(q),
                                            Some(p) => {
                                                if (q - old).abs() < (p - old).abs() {
                                                    pos = Some(q);
                                                }
                                            }
                                        }
                                    }
                                    q += 1;
                                }
                            }
                            let p = match pos {
                                Some(p) => p,
                                None => {
                                    valid = false;
                                    break;
                                }
                            };
                            changes.push((f3, di, is_y, p));
                            cost += (p - old).abs();
                            di += 1;
                        }
                        f3 += 1;
                    }
                    if valid && (!have_best || cost < best_cost) {
                        best_cost = cost;
                        best_changes = changes;
                        have_best = true;
                    }
                    if have_best && best_cost == 0 {
                        // the original returns here: nothing is moved by a cost of zero, so the changes are applied as they are
                        break 'outer;
                    }
                    j += 1;
                }
                i += 1;
            }
        }
    }
    if have_best {
        for &(f, di, is_y, pos) in best_changes.iter() {
            if is_y {
                all[f].doors[di].cell_y = pos;
            } else {
                all[f].doors[di].cell_x = pos;
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct Zone {
    pub i: i32,
    pub j: i32,
    pub w: i32,
    pub h: i32,
}

fn zone_of(i: i32, j: i32, w: i32, h: i32) -> Zone {
    Zone { i, j, w, h }
}

// The cells of an outer wall are 1 in the grid; a cell outside the array is not a wall (JS undefined).
fn wall_at(grid: &Vec<u8>, idx: i32) -> bool {
    if idx < 0 || (idx as usize) >= grid.len() {
        return false;
    }
    grid[idx as usize] == 1
}

// overlaps(pos) of reserveHallFlight, for a door moved to `pos` along its own line.
fn door_overlaps(zone: &Zone, d: &Door, pos: i32) -> bool {
    let x = if d.rotation != 0 { d.cell_x - 2 } else { pos };
    let y = if d.rotation != 0 { pos } else { d.cell_y - 2 };
    let dw = if d.rotation != 0 { 5 } else { d.w };
    let dh = if d.rotation != 0 { d.w } else { 5 };
    zone.i < x + dw && x < zone.i + zone.w && zone.j < y + dh && y < zone.j + zone.h
}
