// worldgen::civicplan - civic.js: the reserved buildings of a village or town (town hall, police station, clinic, supermarket,
// playgrounds). The river network reads two things of it: the street cells the plan removes and the lattice cells its lots
// cover, which no river crosses. Nothing else in our world reads it (roads.rs still builds the streets without it).
// The choices are made in the same order as the JavaScript, so the plan is the same one. The building footprints ("site") are only
// tried for fit, as far as they decide which lots are taken; their positions are not kept.

use crate::biome::biome_weights;
use crate::hash::Seed;
use crate::organic_rng::{js_hypot, js_round};
use crate::rng::MixRng;
use crate::roads::{dir_x, dir_y, iabs, Town, COUNTRY_LOT_CHANCE, DESERT_LOT_CHANCE, HAMLET, TOWN};

const OMT: f64 = 960.0;
pub const CONN_CELL: u8 = 2;
pub const STREET_CELL: u8 = 1;

// A rectangle of lattice cells: 0 none, STREET_CELL or CONN_CELL.
#[derive(Clone)]
pub struct Grid {
    pub x0: i32,
    pub y0: i32,
    pub w: i32,
    pub h: i32,
    pub c: Vec<u8>,
}

impl Grid {
    pub fn new(x0: i32, y0: i32, w: i32, h: i32) -> Grid {
        Grid { x0: x0, y0: y0, w: w, h: h, c: vec![0u8; (w * h) as usize] }
    }
    pub fn inside(&self, x: i32, y: i32) -> bool {
        x >= self.x0 && y >= self.y0 && x < self.x0 + self.w && y < self.y0 + self.h
    }
    pub fn get(&self, x: i32, y: i32) -> u8 {
        if !self.inside(x, y) {
            return 0;
        }
        self.c[((y - self.y0) * self.w + (x - self.x0)) as usize]
    }
    pub fn has(&self, x: i32, y: i32) -> bool {
        self.get(x, y) != 0
    }
    pub fn set(&mut self, x: i32, y: i32, v: u8) {
        if self.inside(x, y) {
            let k = ((y - self.y0) * self.w + (x - self.x0)) as usize;
            self.c[k] = v;
        }
    }
}

// A lot of the plan: its centre cell, and whether it spans three cells in x or y (the middle one a removed street).
#[derive(Clone, Copy)]
pub struct CivicLot {
    pub i: i32,
    pub j: i32,
    pub wide_x: bool,
    pub wide_y: bool,
}

pub struct CivicPlan {
    pub removed: Vec<(i32, i32)>,
    pub lots: Vec<CivicLot>, // the civic buildings, then the playgrounds
}

#[derive(Clone, Copy)]
struct Vacant {
    i: i32,
    j: i32,
    front: i32,
    town: bool,
    kept: bool,
}

// A lot that could take a civic building: `n` of the plain lots in `takes` are consumed, `mw` is the building's width in modules.
#[derive(Clone, Copy)]
struct Option_ {
    i: i32,
    j: i32,
    wx: i32,
    wy: i32,
    front: i32,
    cut: bool,
    cut_at: (i32, i32),
    takes: [(i32, i32); 2],
    n: usize,
    mw: i32,
    dist: f64,
}

fn lot_w(o: &Option_) -> f64 {
    if o.wx != 0 { 3.0 * OMT } else { OMT }
}
fn lot_h(o: &Option_) -> f64 {
    if o.wy != 0 { 3.0 * OMT } else { OMT }
}

fn max2(a: f64, b: f64) -> f64 {
    if a > b { a } else { b }
}
fn min2(a: f64, b: f64) -> f64 {
    if a < b { a } else { b }
}

// site(lot, mw, mh, cells) of civic.js: is there a place in the lot for a building of mw x mh modules, facing `front`?
fn site(lot: &Option_, mw: i32, mh: i32, cells: &Grid) -> bool {
    let front = lot.front;
    let nx = dir_x(front) as f64;
    let ny = dir_y(front) as f64;
    let ax = dir_x(front) != 0;
    let ay = dir_y(front) != 0;
    let w = ((if ax { mh } else { mw }) * 240) as f64;
    let h = ((if ax { mw } else { mh }) * 240) as f64;
    let lx = (lot.i as f64) * OMT;
    let ly = (lot.j as f64) * OMT;
    let lw = lot_w(lot);
    let lh = lot_h(lot);
    let ext = max2(0.0, OMT - 240.0 - (if ax { lw } else { lh }) / 2.0);
    let left = lx - lw / 2.0 + 20.0 - (if nx < 0.0 { ext } else { 0.0 });
    let right = lx + lw / 2.0 - 20.0 + (if nx > 0.0 { ext } else { 0.0 });
    let top = ly - lh / 2.0 + 20.0 - (if ny < 0.0 { ext } else { 0.0 });
    let bottom = ly + lh / 2.0 - 20.0 + (if ny > 0.0 { ext } else { 0.0 });
    let laterals = [0.5, 0.2, 0.8, 0.0, 1.0];
    for q in 0..5 {
        let lateral = laterals[q];
        let mut x = if nx < 0.0 { left } else if nx > 0.0 { right - w } else { left + (right - left - w) * lateral };
        let mut y = if ny < 0.0 { top } else if ny > 0.0 { bottom - h } else { top + (bottom - top - h) * lateral };
        let cx = (lx / 1000.0).floor();
        let cy = (ly / 1000.0).floor();
        let xx = max2(cx * 1000.0, min2(x, (cx + 1.0) * 1000.0 - w));
        let yy = max2(cy * 1000.0, min2(y, (cy + 1.0) * 1000.0 - h));
        if (ax && xx != x) || (ay && yy != y) {
            continue;
        }
        x = js_round(xx / 20.0) * 20.0;
        y = js_round(yy / 20.0) * 20.0;
        if x < left || x + w > right || y < top || y + h > bottom || x < cx * 1000.0 || x + w > (cx + 1.0) * 1000.0 || y < cy * 1000.0 || y + h > (cy + 1.0) * 1000.0 {
            continue;
        }
        if js_hypot(max2(x, min2(0.0, x + w)), max2(y, min2(0.0, y + h))) < 450.0 {
            continue;
        }
        let mut blocked = false;
        let gy0 = ((y - 140.0) / OMT).floor() as i32 - 1;
        let gy1 = ((y + h + 140.0) / OMT).ceil() as i32;
        let gx0 = ((x - 140.0) / OMT).floor() as i32 - 1;
        let gx1 = ((x + w + 140.0) / OMT).ceil() as i32;
        for gy in gy0..(gy1 + 1) {
            for gx in gx0..(gx1 + 1) {
                if !cells.has(gx, gy) {
                    continue;
                }
                for d in 0..2 {
                    let dx = if d == 0 { 1 } else { 0 };
                    let dy = 1 - dx;
                    if cells.has(gx + dx, gy + dy) {
                        let ex = max2(max2(x - ((gx + dx) as f64) * OMT, 0.0), (gx as f64) * OMT - x - w);
                        let ey = max2(max2(y - ((gy + dy) as f64) * OMT, 0.0), (gy as f64) * OMT - y - h);
                        if js_hypot(ex, ey) < 140.0 {
                            blocked = true;
                        }
                    }
                }
            }
        }
        let mut frontage = f64::INFINITY;
        let px = x + w / 2.0 + nx * w / 2.0;
        let py = y + h / 2.0 + ny * h / 2.0;
        let fy0 = (py / OMT).floor() as i32 - 1;
        let fy1 = (py / OMT).ceil() as i32 + 1;
        let fx0 = (px / OMT).floor() as i32 - 1;
        let fx1 = (px / OMT).ceil() as i32 + 1;
        for gy in fy0..(fy1 + 1) {
            for gx in fx0..(fx1 + 1) {
                if !cells.has(gx, gy) {
                    continue;
                }
                for d in 0..2 {
                    let dx = if d == 0 { 1 } else { 0 };
                    let dy = 1 - dx;
                    if cells.has(gx + dx, gy + dy) {
                        let ex = max2(max2((gx as f64) * OMT - px, 0.0), px - ((gx + dx) as f64) * OMT);
                        let ey = max2(max2((gy as f64) * OMT - py, 0.0), py - ((gy + dy) as f64) * OMT);
                        frontage = min2(frontage, js_hypot(ex, ey));
                    }
                }
            }
        }
        if !blocked && frontage >= 260.0 && frontage <= 380.0 {
            return true;
        }
    }
    false
}

// canRemove(cells, removed, lots, consumed): taking the cell away keeps every route between its neighbours, and every lot that is not
// consumed keeps a road at its side.
fn can_remove(cells: &Grid, at: (i32, i32), lots: &Vec<Vacant>, consumed: &Vec<(i32, i32)>) -> bool {
    let (rx, ry) = at;
    let mut near: Vec<(i32, i32)> = Vec::new();
    for d in 0..4 {
        let x = rx + dir_x(d);
        let y = ry + dir_y(d);
        if cells.has(x, y) {
            near.push((x, y));
        }
    }
    if near.len() > 1 {
        let mut pending = near.len() - 1;
        let mut wanted = vec![0u8; cells.c.len()]; // 1 pending, 2 seen
        for i in 1..near.len() {
            let k = ((near[i].1 - cells.y0) * cells.w + (near[i].0 - cells.x0)) as usize;
            wanted[k] = 1;
        }
        let mut queue: Vec<(i32, i32)> = vec![near[0]];
        let start = ((near[0].1 - cells.y0) * cells.w + (near[0].0 - cells.x0)) as usize;
        wanted[start] = 2;
        let mut i = 0;
        while i < queue.len() && pending > 0 {
            let (x, y) = queue[i];
            for d in 0..4 {
                let qx = x + dir_x(d);
                let qy = y + dir_y(d);
                if (qx != rx || qy != ry) && cells.has(qx, qy) {
                    let k = ((qy - cells.y0) * cells.w + (qx - cells.x0)) as usize;
                    if wanted[k] != 2 {
                        if wanted[k] == 1 {
                            pending -= 1;
                        }
                        wanted[k] = 2;
                        queue.push((qx, qy));
                    }
                }
            }
            i += 1;
        }
        if pending > 0 {
            return false;
        }
    }
    for q in 0..lots.len() {
        let l = lots[q];
        if consumed.contains(&(l.i, l.j)) || iabs(l.i - rx) + iabs(l.j - ry) != 1 {
            continue;
        }
        let mut served = false;
        for d in 0..4 {
            let x = l.i + dir_x(d);
            let y = l.j + dir_y(d);
            if (x != rx || y != ry) && cells.has(x, y) {
                served = true;
            }
        }
        if !served {
            return false;
        }
    }
    true
}

// buildingLots(seed, cells, true, bounds): every cell beside a road cell within `r` of (cx, cy), with its roll. `list` holds the road
// cells; the lots come out in another order than the original's, which nothing below depends on (every choice sorts by a total order).
fn vacant_lots(seed: &Seed, cells: &Grid, cx: i32, cy: i32, r: i32) -> Vec<Vacant> {
    let mut lots: Vec<Vacant> = Vec::new();
    let mut seen = Grid::new(cx - r - 2, cy - r - 2, 2 * r + 5, 2 * r + 5);
    for y in (cy - r)..(cy + r + 1) {
        for x in (cx - r)..(cx + r + 1) {
            if !cells.has(x, y) {
                continue;
            }
            for d in 0..4 {
                let lx = x + dir_x(d);
                let ly = y + dir_y(d);
                if cells.has(lx, ly) || seen.has(lx, ly) {
                    continue;
                }
                seen.set(lx, ly, 1);
                let mut key = seed.key();
                key.word("lot");
                key.int(lx as i64);
                key.int(ly as i64);
                let mut rng = MixRng::from_key(&key);
                let mut fronts = [0i32; 4];
                let mut n = 0usize;
                let mut town = false;
                for e in 0..4 {
                    let kind = cells.get(lx + dir_x(e), ly + dir_y(e));
                    if kind != 0 {
                        fronts[n] = e;
                        n += 1;
                        if kind == STREET_CELL {
                            town = true;
                        }
                    }
                }
                let chance = if town {
                    0.75
                } else {
                    COUNTRY_LOT_CHANCE + (DESERT_LOT_CHANCE - COUNTRY_LOT_CHANCE) * biome_weights(seed, (lx as f64) * OMT, (ly as f64) * OMT).desert
                };
                let kept = rng.next() < chance;
                let front = fronts[(rng.next() * (n as f64)).floor() as usize];
                lots.push(Vacant { i: lx, j: ly, front: front, town: town, kept: kept });
            }
        }
    }
    lots
}

// No other town round has its centre nearer the lot (a tie goes to the northern, then western town).
fn owns(town: &Town, others: &Vec<Town>, i: i32, j: i32) -> bool {
    let d = js_hypot((i - town.cx) as f64, (j - town.cy) as f64);
    for q in 0..others.len() {
        let t = others[q];
        let e = js_hypot((i - t.cx) as f64, (j - t.cy) as f64);
        if e < d || (e == d && (t.ty < town.ty || (t.ty == town.ty && t.tx < town.tx))) {
            return false;
        }
    }
    true
}

// How far a cell's centre is from the town's centre.
fn dist_of(town: &Town, i: i32, j: i32) -> f64 {
    js_hypot((i as f64) * OMT - (town.cx as f64) * OMT, (j as f64) * OMT - (town.cy as f64) * OMT)
}

fn before(a: &Option_, b: &Option_) -> bool {
    if a.dist != b.dist {
        return a.dist < b.dist;
    }
    if a.i != b.i {
        return a.i < b.i;
    }
    if a.j != b.j {
        return a.j < b.j;
    }
    a.front < b.front
}

fn sort_options(v: &mut Vec<Option_>) {
    for i in 1..v.len() {
        let item = v[i];
        let mut at = i;
        while at > 0 && before(&item, &v[at - 1]) {
            v[at] = v[at - 1];
            at -= 1;
        }
        v[at] = item;
    }
}

fn takes_any(o: &Option_, list: &Vec<(i32, i32)>) -> bool {
    for k in 0..o.n {
        if list.contains(&o.takes[k]) {
            return true;
        }
    }
    false
}

fn overlap(a: &Option_, b: &Option_) -> bool {
    (((a.i - b.i) as f64) * OMT).abs() * 2.0 < lot_w(a) + lot_w(b) && (((a.j - b.j) as f64) * OMT).abs() * 2.0 < lot_h(a) + lot_h(b)
}

fn compatible(a: &Option_, b: &Option_) -> bool {
    for k in 0..a.n {
        for q in 0..b.n {
            if a.takes[k] == b.takes[q] {
                return false;
            }
        }
    }
    !overlap(a, b) && js_hypot(((a.i - b.i) as f64) * OMT, ((a.j - b.j) as f64) * OMT) <= 3.0 * OMT
}

fn digits(key: &mut crate::hash::Key, v: i64) {
    let mut u = if v < 0 { -v } else { v };
    if v < 0 {
        key.byte(45);
    }
    let mut d = [0u8; 20];
    let mut n = 0usize;
    loop {
        d[n] = 48 + (u % 10) as u8;
        n += 1;
        u = u / 10;
        if u == 0 {
            break;
        }
    }
    while n > 0 {
        n -= 1;
        key.byte(d[n]);
    }
}

// civicPlan(seed, town). `cells` is roadCells of the town's region (streets and connectors of the 3 x 3 regions round it), `streets`
// the town's own streets (buildTown), `protected` the connector cells. The three share one rectangle; cells and streets are changed
// while the plan is made and put back.
pub fn civic_plan(seed: &Seed, town: &Town, cells: &mut Grid, streets: &mut Grid, protected: &Grid) -> CivicPlan {
    let mut plan = CivicPlan { removed: Vec::new(), lots: Vec::new() };
    if town.class == HAMLET {
        return plan;
    }
    let vacant = vacant_lots(seed, cells, town.cx, town.cy, town.size + 3);
    let mut all: Vec<Vacant> = Vec::new();
    for q in 0..vacant.len() {
        if vacant[q].kept {
            all.push(vacant[q]);
        }
    }
    let tcx = town.cx;
    let tcy = town.cy;
    // owns(l): no other town round has its centre nearer the lot (a tie goes to the northern, then western town)
    let mut others: Vec<Town> = Vec::new();
    for ty in (town.ty - 1)..(town.ty + 2) {
        for tx in (town.tx - 1)..(town.tx + 2) {
            if tx == town.tx && ty == town.ty {
                continue;
            }
            let t = crate::roads::town_at(seed, tx, ty);
            if t.ok {
                others.push(t);
            }
        }
    }
    let inside = (town.size + 1) as f64;
    let mut own: Vec<Vacant> = Vec::new();
    for q in 0..all.len() {
        let l = all[q];
        if l.town && owns(town, &others, l.i, l.j) && js_hypot((l.i - tcx) as f64, (l.j - tcy) as f64) <= inside {
            own.push(l);
        }
    }
    let mut by_key = Grid::new(cells.x0, cells.y0, cells.w, cells.h);
    for q in 0..own.len() {
        by_key.set(own[q].i, own[q].j, 1);
    }
    let none: Vec<(i32, i32)> = Vec::new();
    let mut options: Vec<Option_> = Vec::new(); // first the pairs of lots across a street, then (from `n_pairs`) the single lots
    for q in 0..own.len() {
        let l = own[q];
        for axis in 0..2 {
            let dx = if axis == 0 { 1 } else { 0 };
            let dy = 1 - dx;
            let other = (l.i + 2 * dx, l.j + 2 * dy);
            let cut = (l.i + dx, l.j + dy);
            if !by_key.has(other.0, other.1) || cells.get(cut.0, cut.1) != STREET_CELL || protected.has(cut.0, cut.1) || !streets.has(cut.0, cut.1) || !can_remove(streets, cut, &Vec::new(), &none) {
                continue;
            }
            let consumes = vec![(l.i, l.j), other];
            if !can_remove(cells, cut, &all, &consumes) {
                continue;
            }
            for f in 0..2 {
                let front = if dx != 0 { 2 * f } else { 1 + 2 * f };
                if !cells.has(l.i + dx + dir_x(front), l.j + dy + dir_y(front)) {
                    continue;
                }
                let o = Option_ { i: cut.0, j: cut.1, wx: dx, wy: dy, front: front, cut: true, cut_at: cut, takes: [(l.i, l.j), other], n: 2, mw: 3, dist: dist_of(town, cut.0, cut.1) };
                let was = cells.get(cut.0, cut.1);
                cells.set(cut.0, cut.1, 0);
                let fits = site(&o, 3, 3, cells);
                cells.set(cut.0, cut.1, was);
                if fits {
                    options.push(o);
                }
            }
        }
    }
    sort_options(&mut options);
    let n_pairs = options.len();
    let mut singles: Vec<Option_> = Vec::new();
    for q in 0..vacant.len() {
        let l = vacant[q];
        if !(l.town && owns(town, &others, l.i, l.j) && js_hypot((l.i - tcx) as f64, (l.j - tcy) as f64) <= inside) {
            continue;
        }
        for front in 0..4 {
            if !cells.has(l.i + dir_x(front), l.j + dir_y(front)) {
                continue;
            }
            let o = Option_ { i: l.i, j: l.j, wx: 0, wy: 0, front: front, cut: false, cut_at: (0, 0), takes: [(l.i, l.j), (0, 0)], n: 1, mw: 2, dist: dist_of(town, l.i, l.j) };
            if site(&o, 2, 3, cells) {
                singles.push(o);
            }
        }
    }
    sort_options(&mut singles);
    for q in 0..singles.len() {
        options.push(singles[q]);
    }
    let mut selected: Vec<Option_> = Vec::new();
    'search: for h in 0..options.len() {
        let hall = options[h];
        for p in 0..options.len() {
            let police = options[p];
            if !compatible(&hall, &police) {
                continue;
            }
            if police.cut {
                let mut was = 0u8;
                if hall.cut {
                    was = streets.get(hall.cut_at.0, hall.cut_at.1);
                    streets.set(hall.cut_at.0, hall.cut_at.1, 0);
                }
                let ok = can_remove(streets, police.cut_at, &Vec::new(), &none);
                if hall.cut {
                    streets.set(hall.cut_at.0, hall.cut_at.1, was);
                }
                if !ok {
                    continue;
                }
            }
            let mut was_hall = 0u8;
            if hall.cut {
                was_hall = cells.get(hall.cut_at.0, hall.cut_at.1);
                cells.set(hall.cut_at.0, hall.cut_at.1, 0);
            }
            let mut ok = true;
            if police.cut {
                let mut consumes: Vec<(i32, i32)> = Vec::new();
                for k in 0..hall.n {
                    consumes.push(hall.takes[k]);
                }
                for k in 0..police.n {
                    consumes.push(police.takes[k]);
                }
                ok = can_remove(cells, police.cut_at, &all, &consumes);
            }
            let mut was_police = 0u8;
            if police.cut {
                was_police = cells.get(police.cut_at.0, police.cut_at.1);
                cells.set(police.cut_at.0, police.cut_at.1, 0);
            }
            // cells is now `next`: without the two cuts
            ok = ok && site(&hall, hall.mw, 3, cells) && site(&police, police.mw, 3, cells);
            let mut clinic: Option<Option_> = None;
            if ok && own.len() >= 12 {
                for k in n_pairs..options.len() {
                    let l = options[k];
                    if compatible(&hall, &l) && !overlap(&police, &l) && !shares(&l, &police) && site(&l, 2, 3, cells) {
                        clinic = Some(l);
                        break;
                    }
                }
                ok = clinic.is_some();
            }
            if police.cut {
                cells.set(police.cut_at.0, police.cut_at.1, was_police);
            }
            if hall.cut {
                cells.set(hall.cut_at.0, hall.cut_at.1, was_hall);
            }
            if !ok {
                continue;
            }
            selected.push(hall);
            selected.push(police);
            if let Some(c) = clinic {
                selected.push(c);
            }
            break 'search;
        }
    }
    // one supermarket per village or town, the free large (or else single) lot nearest the centre
    let mut used: Vec<(i32, i32)> = Vec::new();
    for q in 0..selected.len() {
        for k in 0..selected[q].n {
            used.push(selected[q].takes[k]);
        }
        if selected[q].cut {
            plan.removed.push(selected[q].cut_at);
        }
    }
    if selected.len() > 0 {
        let mut sorted = options.clone();
        sort_options(&mut sorted);
        for q in 0..sorted.len() {
            let opt = sorted[q];
            if takes_any(&opt, &used) || (opt.cut && plan.removed.contains(&opt.cut_at)) {
                continue;
            }
            let mut taken = false;
            for s in 0..selected.len() {
                if overlap(&selected[s], &opt) {
                    taken = true;
                }
            }
            if taken {
                continue;
            }
            // the cells removed so far, taken out of both sets
            let mut was_streets: Vec<u8> = Vec::new();
            let mut was_cells: Vec<u8> = Vec::new();
            for k in 0..plan.removed.len() {
                let (x, y) = plan.removed[k];
                was_streets.push(streets.get(x, y));
                was_cells.push(cells.get(x, y));
                streets.set(x, y, 0);
                cells.set(x, y, 0);
            }
            let mut ok = true;
            if opt.cut {
                ok = can_remove(streets, opt.cut_at, &Vec::new(), &none);
                if ok {
                    let mut consumes = used.clone();
                    for k in 0..opt.n {
                        consumes.push(opt.takes[k]);
                    }
                    ok = can_remove(cells, opt.cut_at, &all, &consumes);
                }
            }
            let mut was_opt = 0u8;
            if opt.cut {
                was_opt = cells.get(opt.cut_at.0, opt.cut_at.1);
                cells.set(opt.cut_at.0, opt.cut_at.1, 0);
            }
            ok = ok && site(&opt, opt.mw, 3, cells);
            for s in 0..selected.len() {
                ok = ok && site(&selected[s], selected[s].mw, 3, cells);
            }
            if opt.cut {
                cells.set(opt.cut_at.0, opt.cut_at.1, was_opt);
            }
            let mut k = plan.removed.len();
            while k > 0 {
                k -= 1;
                let (x, y) = plan.removed[k];
                streets.set(x, y, was_streets[k]);
                cells.set(x, y, was_cells[k]);
            }
            if ok {
                selected.push(opt);
                if opt.cut {
                    plan.removed.push(opt.cut_at);
                }
                break;
            }
        }
    }
    let mut consumed: Vec<(i32, i32)> = Vec::new();
    for q in 0..selected.len() {
        let s = selected[q];
        plan.lots.push(CivicLot { i: s.i, j: s.j, wide_x: s.wx != 0, wide_y: s.wy != 0 });
        for k in 0..s.n {
            consumed.push(s.takes[k]);
        }
    }
    // open playground lots in the residential ring (1 per village, 2 per town), never beside the civic set
    let mut ring: Vec<(u32, i32, i32)> = Vec::new(); // hash, i, j
    for q in 0..own.len() {
        let l = own[q];
        if consumed.contains(&(l.i, l.j)) || dist_of(town, l.i, l.j) < 2.5 * OMT {
            continue;
        }
        let mut clear = true;
        for s in 0..selected.len() {
            if !(js_hypot(((selected[s].i - l.i) as f64) * OMT, ((selected[s].j - l.j) as f64) * OMT) >= 1.9 * OMT) {
                clear = false;
            }
        }
        if !clear {
            continue;
        }
        let mut key = seed.key();
        key.int(town.tx as i64);
        key.int(town.ty as i64);
        key.byte(124);
        digits(&mut key, (l.i as i64) * 960);
        key.byte(95);
        digits(&mut key, (l.j as i64) * 960);
        let item = (key.hash(), l.i, l.j);
        let mut at = ring.len();
        ring.push(item);
        while at > 0 && (item.0 < ring[at - 1].0 || (item.0 == ring[at - 1].0 && (item.1 < ring[at - 1].1 || (item.1 == ring[at - 1].1 && item.2 < ring[at - 1].2)))) {
            ring[at] = ring[at - 1];
            at -= 1;
        }
        ring[at] = item;
    }
    let limit = if town.class == TOWN { 2 } else { 1 };
    let mut playgrounds: Vec<(i32, i32)> = Vec::new();
    for q in 0..ring.len() {
        if playgrounds.len() >= limit {
            break;
        }
        let (_, i, j) = ring[q];
        let mut front = false;
        for d in 0..4 {
            let at = (i + dir_x(d), j + dir_y(d));
            if cells.has(at.0, at.1) && !plan.removed.contains(&at) {
                front = true;
                break;
            }
        }
        let mut crowded = false;
        for p in 0..playgrounds.len() {
            if js_hypot(((playgrounds[p].0 - i) as f64) * OMT, ((playgrounds[p].1 - j) as f64) * OMT) < 3.0 * OMT {
                crowded = true;
            }
        }
        if !front || crowded {
            continue;
        }
        playgrounds.push((i, j));
        plan.lots.push(CivicLot { i: i, j: j, wide_x: false, wide_y: false });
    }
    plan
}

fn shares(a: &Option_, b: &Option_) -> bool {
    for k in 0..a.n {
        for q in 0..b.n {
            if a.takes[k] == b.takes[q] {
                return true;
            }
        }
    }
    false
}
