// housewalls - the walls, doors and windows of a house plan as template pieces. Ports these of ZombieGame's public/plan-walls.js:
//   wallCells (the plain-rectangle path), packRuns, packSizes, runsOf, packWalls (with the outer strips, inner pieces and stubs
//   of thin-walls.js), windowPieces and planTemplate; and of windows.js: placeWindows (with addWindowRun);
//   and of door-swing.js the swing is NOT ported (it only tags double doors; it moves no piece).
// Boxes are [x0, y0, x1, y1] in units of 20 per cell (CELL), with the thicknesses of thin-walls.js: OUTER_WALL 12, INNER_WALL 6,
// INNER_REACH 7. They are integers, as are all the numbers here.
// The window placement draws from makeRng(JSON.stringify([roomOf, fineOf, doors]), 'windows'): the text of those three is built
// exactly as JSON.stringify writes it (see plan_json), because the hash is taken of it.
// std only, no closures in the loops.

use crate::houserooms::{Plan, Door, KIND_FRONT, KIND_INNER, UNIT, BATHROOM};
use crate::housewfc::HouseRng;
use crate::organic_rng::make_rng;

pub const T_WALL: u8 = 0;
pub const T_WALL2: u8 = 1;
pub const T_WALL3: u8 = 2;
pub const T_DOOR: u8 = 3;
pub const T_POST: u8 = 4;

pub const CELL: i32 = 20;
pub const OUTER_WALL: i32 = 12;
pub const INNER_WALL: i32 = 6;
pub const INNER_REACH: i32 = 7;

pub fn piece_type_name(t: u8) -> &'static str {
    match t {
        T_WALL => "wall",
        T_WALL2 => "wall2",
        T_WALL3 => "wall3",
        T_DOOR => "door",
        _ => "post",
    }
}

#[derive(Clone)]
pub struct Piece {
    pub typ: u8,
    pub cell_x: i32,
    pub cell_y: i32,
    pub rotation: i32,
    pub bx: [i32; 4],
    pub outer: bool,
    pub inner: bool,
    pub stub: bool,
    pub window: bool,
    pub room: i32,
    pub len: i32,
    pub locked: bool,
    pub floor: i32,
}

pub struct Template {
    pub cw: i32,
    pub ch: i32,
    pub pieces: Vec<Piece>,
}

fn blank(typ: u8, cell_x: i32, cell_y: i32, rotation: i32) -> Piece {
    Piece {
        typ,
        cell_x,
        cell_y,
        rotation,
        bx: [0; 4],
        outer: false,
        inner: false,
        stub: false,
        window: false,
        room: -1,
        len: 0,
        locked: false,
        floor: 0,
    }
}

// NCELLS of plan-walls.js: the cells a piece covers, in order along its axis.
fn ncells(t: u8) -> i32 {
    match t {
        T_WALL => 4,
        T_WALL2 => 2,
        T_WALL3 => 3,
        T_DOOR => 2,
        _ => 1,
    }
}

fn piece_cells(p: &Piece) -> Vec<(i32, i32)> {
    let n = ncells(p.typ);
    let vertical = p.typ != T_POST && p.rotation == 1;
    let mut out: Vec<(i32, i32)> = Vec::new();
    for k in 0..n {
        if vertical {
            out.push((p.cell_x, p.cell_y + k));
        } else {
            out.push((p.cell_x + k, p.cell_y));
        }
    }
    out
}

// The cell index of (i, j) in a cw x ch grid, or -1 outside it. (A flat index that wraps into the next row is NOT outside: the
// original indexes flat arrays, so callers that index flat get the flat index.)
fn idx_of(cw: i32, ch: i32, i: i32, j: i32) -> i32 {
    if i < 0 || j < 0 || i >= cw || j >= ch {
        -1
    } else {
        j * cw + i
    }
}

// wallCells(plan) for a plan with no masked units: the outer ring of the footprint, then every boundary between two rooms.
pub fn wall_cells(plan: &Plan) -> Vec<bool> {
    let cw = plan.cw;
    let ch = plan.ch;
    let grid = &plan.fine_of;
    let m = UNIT;
    let gh = grid.len() as i32;
    let gw = grid[0].len() as i32;
    let mut cells: Vec<bool> = vec![false; (cw * ch) as usize];
    for i in 0..cw {
        cells[(0 * cw + i) as usize] = true;
        cells[((ch - 1) * cw + i) as usize] = true;
    }
    for j in 0..ch {
        cells[(j * cw) as usize] = true;
        cells[(j * cw + cw - 1) as usize] = true;
    }
    for my in 0..gh {
        for mx in 1..gw {
            if grid[my as usize][mx as usize] != grid[my as usize][(mx - 1) as usize] {
                for j in (m * my)..(m * my + m) {
                    cells[(j * cw + m * mx) as usize] = true;
                }
            }
        }
    }
    for my in 1..gh {
        for mx in 0..gw {
            if grid[my as usize][mx as usize] != grid[(my - 1) as usize][mx as usize] {
                for i in (m * mx)..(m * mx + m) {
                    cells[((m * my) * cw + i) as usize] = true;
                }
            }
        }
    }
    cells
}

// packSizes(len): 4-cell pieces, then 2-cell ones, a single cell last.
fn pack_sizes(len: i32) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::new();
    let mut left = len;
    while left > 0 {
        if left >= 4 {
            out.push(4);
            left -= 4;
        } else if left >= 2 {
            out.push(2);
            left -= 2;
        } else {
            out.push(1);
            left -= 1;
        }
    }
    out
}

// runsOf over an ascending list: (start, len) pairs.
fn runs_of(values: &Vec<i32>) -> Vec<(i32, i32)> {
    let mut runs: Vec<(i32, i32)> = Vec::new();
    if values.len() == 0 {
        return runs;
    }
    let mut start = values[0];
    let mut len = 1;
    for i in 1..values.len() {
        if values[i] == values[i - 1] + 1 {
            len += 1;
        } else {
            runs.push((start, len));
            start = values[i];
            len = 1;
        }
    }
    runs.push((start, len));
    runs
}

// packRuns(work): takes the cells out of `work` as pieces: rows first (runs of two or more, an odd cell left over), then columns.
fn pack_runs(work: &mut Vec<bool>, cw: i32, ch: i32) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    for j in 0..ch {
        let mut is: Vec<i32> = Vec::new();
        for i in 0..cw {
            if work[(j * cw + i) as usize] {
                is.push(i);
            }
        }
        for (start, len) in runs_of(&is) {
            if len >= 2 {
                let mut pos = start;
                for size in pack_sizes(len - len % 2) {
                    let typ = if size == 4 { T_WALL } else { T_WALL2 };
                    pieces.push(blank(typ, pos, j, 0));
                    for k in 0..size {
                        work[(j * cw + pos + k) as usize] = false;
                    }
                    pos += size;
                }
            }
        }
    }
    for i in 0..cw {
        let mut js: Vec<i32> = Vec::new();
        for j in 0..ch {
            if work[(j * cw + i) as usize] {
                js.push(j);
            }
        }
        for (start, len) in runs_of(&js) {
            let mut pos = start;
            for size in pack_sizes(len) {
                let typ = if size == 4 {
                    T_WALL
                } else if size == 2 {
                    T_WALL2
                } else {
                    T_POST
                };
                let rot = if size == 1 { 0 } else { 1 };
                pieces.push(blank(typ, i, pos, rot));
                for k in 0..size {
                    work[((pos + k) * cw + i) as usize] = false;
                }
                pos += size;
            }
        }
    }
    pieces
}

// packWalls(cells, doors, plan, fixed, windows): the pieces of a floor. Order: the door pieces, the outer pieces, the inner pieces,
// the windows, the stubs (the original's order of pieces).
pub fn pack_walls(cells: &Vec<bool>, doors: &Vec<Door>, plan: &Plan, fixed: &Vec<bool>, windows: &Vec<Piece>) -> Vec<Piece> {
    let cw = plan.cw;
    let ch = plan.ch;
    let n = (cw * ch) as usize;
    let mut work: Vec<bool> = cells.clone();
    let mut door_keys: Vec<bool> = vec![false; n];
    let mut door_pieces: Vec<Piece> = Vec::new();
    for d in doors.iter() {
        for k in 0..d.w {
            let (x, y) = if d.rotation == 0 { (d.cell_x + k, d.cell_y) } else { (d.cell_x, d.cell_y + k) };
            let id = idx_of(cw, ch, x, y);
            if id >= 0 {
                work[id as usize] = false;
                door_keys[id as usize] = true;
            }
        }
        let mut k = 0;
        while k < d.w {
            let (x, y) = if d.rotation == 0 { (d.cell_x + k, d.cell_y) } else { (d.cell_x, d.cell_y + k) };
            door_pieces.push(blank(T_DOOR, x, y, d.rotation));
            k += 2;
        }
    }
    // outdoor: beyond the footprint's rectangle
    let outdoor = |i: i32, j: i32| -> bool { i < 0 || j < 0 || i >= cw || j >= ch };
    let outer_cell = |i: i32, j: i32| -> bool {
        let around: [(i32, i32); 8] = [(0, -1), (0, 1), (-1, 0), (1, 0), (-1, -1), (1, -1), (-1, 1), (1, 1)];
        for &(dx, dy) in around.iter() {
            if outdoor(i + dx, j + dy) {
                return true;
            }
        }
        false
    };
    let mut outer_work: Vec<bool> = vec![false; n];
    let mut inner_work: Vec<bool> = vec![false; n];
    for id in 0..n {
        if !work[id] {
            continue;
        }
        let i = (id as i32) % cw;
        let j = (id as i32) / cw;
        if outer_cell(i, j) {
            outer_work[id] = true;
        } else {
            inner_work[id] = true;
        }
    }
    let outer_p0 = pack_runs(&mut outer_work, cw, ch);
    // what stands in a cell: 0 nothing, 1 an outer strip, 2 an inner wall or door cell
    let mut known: Vec<bool> = vec![false; n];
    for id in 0..n {
        known[id] = cells[id] || door_keys[id] || fixed[id];
    }
    let kind = |i: i32, j: i32| -> i32 {
        let id = idx_of(cw, ch, i, j);
        if id < 0 || !known[id as usize] {
            0
        } else if outer_cell(i, j) {
            1
        } else {
            2
        }
    };
    let mut inner_p = pack_runs(&mut inner_work, cw, ch);
    let mut inner_horizontal: Vec<bool> = Vec::new();
    for p in inner_p.iter() {
        let h = if p.typ == T_POST {
            kind(p.cell_x, p.cell_y - 1) == 0 && kind(p.cell_x, p.cell_y + 1) == 0
        } else {
            p.rotation == 0
        };
        inner_horizontal.push(h);
    }
    // outer pieces: which door pieces are outer, and the outer list (outer strips, outer doors, windows)
    let mut outer_door: Vec<usize> = Vec::new();
    let mut inner_door: Vec<usize> = Vec::new();
    for (k, p) in door_pieces.iter().enumerate() {
        let mut any = false;
        for (i, j) in piece_cells(p) {
            if outer_cell(i, j) {
                any = true;
            }
        }
        if any {
            outer_door.push(k);
        } else {
            inner_door.push(k);
        }
    }
    let n_op = outer_p0.len();
    let n_od = outer_door.len();
    let mut outer_all: Vec<Piece> = Vec::new();
    for p in outer_p0.iter() {
        outer_all.push(p.clone());
    }
    for &k in outer_door.iter() {
        outer_all.push(door_pieces[k].clone());
    }
    for w in windows.iter() {
        outer_all.push(w.clone());
    }
    // which outer piece holds each cell, and along which axis (true: along x)
    let mut owner: Vec<i32> = vec![-1; n];
    for p in outer_all.iter() {
        let axis = axis_of(p, &kind_sides(cw, ch));
        for (i, j) in piece_cells(p) {
            let id = idx_of(cw, ch, i, j);
            if id >= 0 {
                owner[id as usize] = if axis { 1 } else { 0 };
            }
        }
    }
    let sides = kind_sides(cw, ch);
    let owner_axis = |i: i32, j: i32| -> i32 {
        let id = idx_of(cw, ch, i, j);
        if id < 0 {
            -1
        } else {
            owner[id as usize]
        }
    };
    let region_at = |i: i32, j: i32| -> [i32; 4] { region_of(i, j, owner_axis(i, j), cw, ch) };
    let mut stubs: Vec<Piece> = Vec::new();
    for k in 0..outer_all.len() {
        let mut p = outer_all[k].clone();
        let axis = axis_of(&p, &sides);
        let list = piece_cells(&p);
        let own_axis = if axis { 1 } else { 0 };
        let mut bx = region_of(list[0].0, list[0].1, own_axis, cw, ch);
        for &(i, j) in list.iter() {
            let r = region_of(i, j, own_axis, cw, ch);
            bx[0] = min_i(bx[0], r[0]);
            bx[1] = min_i(bx[1], r[1]);
            bx[2] = max_i(bx[2], r[2]);
            bx[3] = max_i(bx[3], r[3]);
        }
        let natural = bx;
        let (fi, fj) = list[0];
        let (li, lj) = list[list.len() - 1];
        let (di, dj) = if axis { (1, 0) } else { (0, 1) };
        if owner_axis(li + di, lj + dj) >= 0 {
            let r = region_at(li + di, lj + dj);
            if axis {
                bx[2] = r[0];
            } else {
                bx[3] = r[1];
            }
        }
        if owner_axis(fi - di, fj - dj) >= 0 {
            let r = region_at(fi - di, fj - dj);
            if axis {
                bx[0] = r[2];
            } else {
                bx[1] = r[3];
            }
        }
        if p.typ == T_DOOR || p.window {
            if axis {
                if bx[2] > natural[2] {
                    stubs.push(stub_piece(li, lj, [natural[2], natural[1], bx[2], natural[3]], true));
                }
                if bx[0] < natural[0] {
                    stubs.push(stub_piece(fi, fj, [bx[0], natural[1], natural[0], natural[3]], true));
                }
            } else {
                if bx[3] > natural[3] {
                    stubs.push(stub_piece(li, lj, [natural[0], natural[3], natural[2], bx[3]], true));
                }
                if bx[1] < natural[1] {
                    stubs.push(stub_piece(fi, fj, [natural[0], bx[1], natural[2], natural[1]], true));
                }
            }
            p.bx = natural;
        } else {
            p.bx = bx;
        }
        p.outer = true;
        outer_all[k] = p;
    }
    // write the outer pieces back
    let mut outer_out: Vec<Piece> = Vec::new();
    for k in 0..n_op {
        outer_out.push(outer_all[k].clone());
    }
    for (q, &k) in outer_door.iter().enumerate() {
        door_pieces[k] = outer_all[n_op + q].clone();
    }
    let mut windows_out: Vec<Piece> = Vec::new();
    for k in (n_op + n_od)..outer_all.len() {
        windows_out.push(outer_all[k].clone());
    }
    // inner pieces: which axis each inner cell runs along
    let mut axis_at: Vec<i32> = vec![-1; n];
    for (k, p) in inner_p.iter().enumerate() {
        let h = inner_horizontal[k];
        let cnt = if p.typ == T_WALL { 4 } else if p.typ == T_WALL2 { 2 } else { 1 };
        for q in 0..cnt {
            let (x, y) = if h { (p.cell_x + q, p.cell_y) } else { (p.cell_x, p.cell_y + q) };
            let id = idx_of(cw, ch, x, y);
            if id >= 0 {
                axis_at[id as usize] = if h { 1 } else { 0 };
            }
        }
    }
    for &k in inner_door.iter() {
        let p = &door_pieces[k];
        for (i, j) in piece_cells(p) {
            let id = idx_of(cw, ch, i, j);
            if id >= 0 {
                axis_at[id as usize] = if p.rotation == 0 { 1 } else { 0 };
            }
        }
    }
    // how far an end of an inner piece runs on, into the cell beyond it
    let reach_into = |i: i32, j: i32, di: i32, dj: i32| -> i32 {
        let r = region_at(i, j);
        if di > 0 {
            r[0] - i * CELL
        } else if di < 0 {
            i * CELL + CELL - r[2]
        } else if dj > 0 {
            r[1] - j * CELL
        } else {
            j * CELL + CELL - r[3]
        }
    };
    let end = |ci: i32, cj: i32, di: i32, dj: i32, horizontal: bool, door: bool| -> i32 {
        let beyond = kind(ci + di, cj + dj);
        let id = idx_of(cw, ch, ci + di, cj + dj);
        if beyond == 2 {
            let want = if horizontal { 1 } else { 0 };
            let have = if id >= 0 { axis_at[id as usize] } else { -1 };
            return if have == want { 0 } else { INNER_REACH };
        }
        if beyond == 1 {
            return if owner_axis(ci + di, cj + dj) >= 0 { reach_into(ci + di, cj + dj, di, dj) } else { 0 };
        }
        if door {
            return 0;
        }
        if kind(ci + dj, cj + di) == 2 || kind(ci - dj, cj - di) == 2 {
            -INNER_REACH
        } else {
            0
        }
    };
    let box_of = |p: &Piece, cnt: i32, horizontal: bool, door: bool| -> [i32; 4] {
        if horizontal {
            let s = end(p.cell_x, p.cell_y, -1, 0, true, door);
            let e = end(p.cell_x + cnt - 1, p.cell_y, 1, 0, true, door);
            let y0 = p.cell_y * CELL + INNER_REACH;
            [p.cell_x * CELL - s, y0, (p.cell_x + cnt) * CELL + e, y0 + INNER_WALL]
        } else {
            let s = end(p.cell_x, p.cell_y, 0, -1, false, door);
            let e = end(p.cell_x, p.cell_y + cnt - 1, 0, 1, false, door);
            let x0 = p.cell_x * CELL + INNER_REACH;
            [x0, p.cell_y * CELL - s, x0 + INNER_WALL, (p.cell_y + cnt) * CELL + e]
        }
    };
    for k in 0..inner_p.len() {
        let cnt = if inner_p[k].typ == T_WALL { 4 } else if inner_p[k].typ == T_WALL2 { 2 } else { 1 };
        let h = inner_horizontal[k];
        let b = box_of(&inner_p[k], cnt, h, false);
        inner_p[k].bx = b;
        inner_p[k].inner = true;
    }
    let mut stubs_inner: Vec<Piece> = Vec::new();
    for &k in inner_door.iter() {
        let p = door_pieces[k].clone();
        let horizontal = p.rotation == 0;
        let run = box_of(&p, 2, horizontal, true);
        let at = if horizontal { 0 } else { 1 };
        let natural = if horizontal {
            [p.cell_x * CELL, run[1], (p.cell_x + 2) * CELL, run[3]]
        } else {
            [run[0], p.cell_y * CELL, run[2], (p.cell_y + 2) * CELL]
        };
        let ci = p.cell_x + if horizontal { 1 } else { 0 };
        let cj = p.cell_y + if horizontal { 0 } else { 1 };
        if run[2 + at] > natural[2 + at] {
            let bx = if horizontal { [natural[2], run[1], run[2], run[3]] } else { [run[0], natural[3], run[2], run[3]] };
            stubs_inner.push(stub_piece(ci, cj, bx, false));
        }
        if run[at] < natural[at] {
            let bx = if horizontal { [run[0], run[1], natural[0], run[3]] } else { [run[0], run[1], run[2], natural[1]] };
            stubs_inner.push(stub_piece(p.cell_x, p.cell_y, bx, false));
        }
        door_pieces[k].bx = natural;
        door_pieces[k].inner = true;
    }
    // the outer door pieces took their boxes in the outer pass (written back above); the inner doors took theirs just now
    let mut out: Vec<Piece> = Vec::new();
    for p in door_pieces.iter() {
        out.push(p.clone());
    }
    for p in outer_out.iter() {
        out.push(p.clone());
    }
    for p in inner_p.iter() {
        out.push(p.clone());
    }
    for p in windows_out.iter() {
        out.push(p.clone());
    }
    for p in stubs.iter() {
        out.push(p.clone());
    }
    for p in stubs_inner.iter() {
        out.push(p.clone());
    }
    out
}

fn stub_piece(cell_x: i32, cell_y: i32, bx: [i32; 4], outer: bool) -> Piece {
    let mut p = blank(T_POST, cell_x, cell_y, 0);
    p.bx = bx;
    p.stub = true;
    p.outer = outer;
    p.inner = !outer;
    p
}

fn min_i(a: i32, b: i32) -> i32 {
    if a < b {
        a
    } else {
        b
    }
}

fn max_i(a: i32, b: i32) -> i32 {
    if a > b {
        a
    } else {
        b
    }
}

// The footprint's rectangle as the sides of a cell are tested (no masked units): the sides helper keeps the call sites short.
pub struct Sides {
    pub cw: i32,
    pub ch: i32,
}

fn kind_sides(cw: i32, ch: i32) -> Sides {
    Sides { cw, ch }
}

// axisOf(p): true when an outer piece runs along x. A post takes the axis of its outdoor sides.
fn axis_of(p: &Piece, s: &Sides) -> bool {
    if p.typ != T_POST {
        return p.rotation != 1;
    }
    let n = p.cell_y - 1 < 0;
    let south = p.cell_y + 1 >= s.ch;
    let w = p.cell_x - 1 < 0;
    let e = p.cell_x + 1 >= s.cw;
    if n || south {
        true
    } else if w || e {
        false
    } else {
        true
    }
}

// regionOf(i, j, axis): the rectangle an outer piece of that axis draws in outer cell (i, j).
fn region_of(i: i32, j: i32, axis: i32, cw: i32, ch: i32) -> [i32; 4] {
    let x0 = i * CELL;
    let y0 = j * CELL;
    let x1 = x0 + CELL;
    let y1 = y0 + CELL;
    let n = j - 1 < 0 || is_outdoor(i, j - 1, cw, ch);
    let s = is_outdoor(i, j + 1, cw, ch);
    let w = is_outdoor(i - 1, j, cw, ch);
    let e = is_outdoor(i + 1, j, cw, ch);
    if axis == 1 && (n || s) {
        return if n { [x0, y0, x1, y0 + OUTER_WALL] } else { [x0, y1 - OUTER_WALL, x1, y1] };
    }
    if axis == 0 && (w || e) {
        return if w { [x0, y0, x0 + OUTER_WALL, y1] } else { [x1 - OUTER_WALL, y0, x1, y1] };
    }
    // the shared cell of a reflex corner: the square beside the outdoor diagonal
    let diag: [(i32, i32); 4] = [(1, -1), (-1, -1), (1, 1), (-1, 1)];
    for &(dx, dy) in diag.iter() {
        if is_outdoor(i + dx, j + dy, cw, ch) {
            return [
                if dx > 0 { x1 - OUTER_WALL } else { x0 },
                if dy > 0 { y1 - OUTER_WALL } else { y0 },
                if dx > 0 { x1 } else { x0 + OUTER_WALL },
                if dy > 0 { y1 } else { y0 + OUTER_WALL },
            ];
        }
    }
    [x0, y0, x1, y1]
}

fn is_outdoor(i: i32, j: i32, cw: i32, ch: i32) -> bool {
    i < 0 || j < 0 || i >= cw || j >= ch
}

// The stub-free stair hut of plan-walls is not needed here; a stair's walls come from planTemplate.

// placeWindows(plan, floor, rng, accepts = always, prefers = always) of windows.js for a plan with no masked units.
pub struct Win {
    pub cell_x: i32,
    pub cell_y: i32,
    pub rotation: i32,
    pub len: i32,
    pub room: i32,
    pub floor: i32,
    pub locked: bool,
}

fn find_starts(occupied: &Vec<bool>, cw: i32, ch: i32, horizontal: bool, cross: i32, start: i32, end: i32, len: i32) -> Vec<i32> {
    let mut found: Vec<i32> = Vec::new();
    let mut k = start + 1;
    while k + len < end {
        let x = if horizontal { k } else { cross };
        let y = if horizontal { cross } else { k };
        let mut blocked = false;
        for q in 0..len {
            let cx = x + if horizontal { q } else { 0 };
            let cy = y + if horizontal { 0 } else { q };
            let id = idx_of(cw, ch, cx, cy);
            if id >= 0 && occupied[id as usize] {
                blocked = true;
            }
        }
        if !blocked {
            found.push(k);
        }
        k += 1;
    }
    found
}

pub fn place_windows(plan: &Plan, floor: i32, rng: &mut HouseRng) -> Vec<Win> {
    let cw = plan.cw;
    let ch = plan.ch;
    let grid = &plan.fine_of;
    let unit = UNIT;
    let gh = grid.len() as i32;
    let gw = grid[0].len() as i32;
    let mut windows: Vec<Win> = Vec::new();
    // wet rooms: their candidate windows, in order of the room's first candidate
    let mut wet_rooms: Vec<i32> = Vec::new();
    let mut wet_options: Vec<Vec<Win>> = Vec::new();
    let mut occupied: Vec<bool> = vec![false; (cw * ch) as usize];
    for d in plan.doors.iter() {
        for k in 0..d.w {
            let (x, y) = if d.rotation != 0 { (d.cell_x, d.cell_y + k) } else { (d.cell_x + k, d.cell_y) };
            let id = idx_of(cw, ch, x, y);
            if id >= 0 {
                occupied[id as usize] = true;
            }
        }
    }
    // addWindowRun for one wall run: cells start..end along the side, held by `room`
    let mut runs_list: Vec<(bool, i32, i32, i32, i32)> = Vec::new();
    for side in 0..4 {
        // 0 N, 1 S, 2 W, 3 E
        let horizontal = side == 0 || side == 1;
        let length = if horizontal { cw } else { ch };
        let cross = if side == 0 || side == 2 { 0 } else if horizontal { ch - 1 } else { cw - 1 };
        let room_at = |k: i32| -> i32 {
            let row = if horizontal { cross } else { k };
            let col = if horizontal { k } else { cross };
            let r = min_i(gh - 1, row / unit);
            let c = min_i(gw - 1, col / unit);
            grid[r as usize][c as usize]
        };
        let mut start = 0;
        while start < length {
            let room = room_at(start);
            let mut end = start + 1;
            while end < length && room_at(end) == room {
                end += 1;
            }
            runs_list.push((horizontal, cross, start, end, room));
            start = end;
        }
    }
    for &(horizontal, cross, start, end, room) in runs_list.iter() {
        if room < 0 || end - start < 4 {
            continue;
        }
        let wet = plan.rooms[room as usize].typ == BATHROOM;
        let mut len = if wet { 2 } else { 3 };
        let mut candidates = find_starts(&occupied, cw, ch, horizontal, cross, start, end, len);
        if candidates.len() == 0 {
            len = 2;
            candidates = find_starts(&occupied, cw, ch, horizontal, cross, start, end, len);
        }
        let best = find_starts(&occupied, cw, ch, horizontal, cross, start, end, len);
        let best2: Vec<i32> = if best.len() == 0 && len == 3 { find_starts(&occupied, cw, ch, horizontal, cross, start, end, 2) } else { Vec::new() };
        if best.len() > 0 {
            candidates = best;
        } else if best2.len() > 0 {
            len = 2;
            candidates = best2;
        }
        if candidates.len() > 0 {
            let pick = (rng.next() * (candidates.len() as f64)).floor() as usize;
            let k = candidates[pick];
            let locked = rng.next() < 0.3;
            let w = Win {
                cell_x: if horizontal { k } else { cross },
                cell_y: if horizontal { cross } else { k },
                rotation: if horizontal { 0 } else { 1 },
                len,
                room,
                floor,
                locked,
            };
            if wet {
                let mut at = usize::MAX;
                for (q, r) in wet_rooms.iter().enumerate() {
                    if *r == room {
                        at = q;
                    }
                }
                if at == usize::MAX {
                    wet_rooms.push(room);
                    wet_options.push(Vec::new());
                    at = wet_rooms.len() - 1;
                }
                wet_options[at].push(w);
            } else {
                windows.push(w);
            }
        }
    }
    // one wet room in three gets no window; the others take one of their candidates
    for q in 0..wet_rooms.len() {
        if rng.next() < 1.0 / 3.0 {
            continue;
        }
        let len_opts = wet_options[q].len();
        let pick = (rng.next() * (len_opts as f64)).floor() as usize;
        let w = Win {
            cell_x: wet_options[q][pick].cell_x,
            cell_y: wet_options[q][pick].cell_y,
            rotation: wet_options[q][pick].rotation,
            len: wet_options[q][pick].len,
            room: wet_options[q][pick].room,
            floor: wet_options[q][pick].floor,
            locked: wet_options[q][pick].locked,
        };
        windows.push(w);
    }
    windows
}

// JSON.stringify([plan.roomOf, plan.fineOf, plan.doors]) as the original writes it: arrays without spaces, null for a missing
// room, a door as {"kind","a","b","cellX","cellY","rotation","w"} in that key order (a front door has "b":null).
pub fn plan_json(plan: &Plan) -> String {
    let mut s = String::from("[");
    s.push_str(&grid_json(&plan.room_of));
    s.push(',');
    s.push_str(&grid_json(&plan.fine_of));
    s.push(',');
    s.push('[');
    for (k, d) in plan.doors.iter().enumerate() {
        if k > 0 {
            s.push(',');
        }
        let kind = if d.kind == KIND_FRONT { "front" } else { "inner" };
        let b = if d.kind == KIND_FRONT || d.b < 0 { String::from("null") } else { d.b.to_string() };
        s.push_str(&format!(
            "{{\"kind\":\"{}\",\"a\":{},\"b\":{},\"cellX\":{},\"cellY\":{},\"rotation\":{},\"w\":{}}}",
            kind, d.a, b, d.cell_x, d.cell_y, d.rotation, d.w
        ));
    }
    s.push(']');
    s.push(']');
    s
}

fn grid_json(grid: &Vec<Vec<i32>>) -> String {
    let mut s = String::from("[");
    for (r, row) in grid.iter().enumerate() {
        if r > 0 {
            s.push(',');
        }
        s.push('[');
        for (c, v) in row.iter().enumerate() {
            if c > 0 {
                s.push(',');
            }
            if *v < 0 {
                s.push_str("null");
            } else {
                s.push_str(&v.to_string());
            }
        }
        s.push(']');
    }
    s.push(']');
    s
}

// planTemplate(plan): the wall pieces of one floor, with its windows.
pub fn plan_template(plan: &Plan) -> Template {
    let seed = plan_json(plan);
    let mut rng = HouseRng::new(make_rng(&seed, &["windows"]));
    let wins = place_windows(plan, plan.floor, &mut rng);
    let cw = plan.cw;
    let ch = plan.ch;
    let mut cells = wall_cells(plan);
    let mut fixed: Vec<bool> = vec![false; (cw * ch) as usize];
    let mut window_pieces: Vec<Piece> = Vec::new();
    for w in wins.iter() {
        for k in 0..w.len {
            let (x, y) = if w.rotation != 0 { (w.cell_x, w.cell_y + k) } else { (w.cell_x + k, w.cell_y) };
            let id = idx_of(cw, ch, x, y);
            if id >= 0 {
                cells[id as usize] = false;
                fixed[id as usize] = true;
            }
        }
        let mut p = blank(if w.len == 3 { T_WALL3 } else { T_WALL2 }, w.cell_x, w.cell_y, w.rotation);
        p.window = true;
        p.room = w.room;
        p.len = w.len;
        p.locked = w.locked;
        p.floor = w.floor;
        window_pieces.push(p);
    }
    let pieces = pack_walls(&cells, &plan.doors, plan, &fixed, &window_pieces);
    Template { cw, ch, pieces }
}

// Used by stairs: the stair search needs the boxes of a plan's pieces and the walls' cells; see housestairs.rs.
pub fn is_door_piece(p: &Piece) -> bool {
    p.typ == T_DOOR
}

pub fn piece_is_stub(p: &Piece) -> bool {
    p.stub
}

pub fn piece_cell_list(p: &Piece) -> Vec<(i32, i32)> {
    piece_cells(p)
}

pub fn piece_ncells(p: &Piece) -> i32 {
    ncells(p.typ)
}

pub fn door_kind_inner(d: &Door) -> bool {
    d.kind == KIND_INNER
}
