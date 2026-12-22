// worldgen::rivers_query - rivers.js, third part: the finished pieces of a region's cells, the point queries river_at and river_near
// (riverAt, riverNear), and the centrelines a lake opens its bays along. See rivers.rs.

use crate::keymap::KeyMap;
use crate::organic_rng::{js_hypot, js_round};
use crate::rivers::{ck, max2, min2, rk, End, Rivers, BROOK, DRY, FLOW_PERIOD, OMT, PTS, REGION, STREAM, VALLEY_HALF, WIDTH};
use crate::rivers_levels::{EndLake, RiverLake, DATA_REACH};

pub const PASS_REACH: u8 = 0;
pub const PASS_SPAWN: u8 = 1;
pub const PASS_BROOK: u8 = 2;

const INFLOW_CELLS: usize = 5;

// Who runs over a piece: cell k of the reach of (qx, qy), of the spawn stream or of the spawn brook.
#[derive(Clone, Copy)]
pub struct Pass {
    pub kind: u8,
    pub qx: i32,
    pub qy: i32,
    pub k: usize,
}

// The drawn stretch of one or more reaches through one cell.
#[derive(Clone)]
pub struct Piece {
    pub i: i32,
    pub j: i32,
    pub prev: Option<(i32, i32)>,
    pub next: Option<(i32, i32)>,
    pub cls: u8,
    pub taper: f64,
    pub road: bool,
    pub shared: i32,
    pub sea_out: bool,
    pub passes: Vec<Pass>,
    pub down_pass: Option<Pass>,
    pub half_w: f64,
    pub pts: Vec<f64>, // x, y, ...; shorter than 26 where the piece runs into the sea
    pub len: f64,
    pub mouth: bool,
    levels: Vec<f64>, // per point, empty until asked
    arc: Vec<f64>,
}

#[derive(Clone)]
pub struct CellPieces {
    pub i: i32,
    pub j: i32,
    pub pieces: Vec<Piece>,
}

pub struct RegionData {
    pub rx: i32,
    pub ry: i32,
    at: KeyMap,
    pub cells: Vec<CellPieces>,
    pub end: Option<End>,       // the tree end at the region's node
    pub lake: Option<EndLake>,  // and its lake
    pub lake_level: f64,
    pub mouths: Vec<(f64, f64, u8)>,
    pub crossings: Vec<(i32, i32, u8)>,
    pub river_lake: Option<RiverLake>,
}

// A river near a point: the piece and where on it. The levels and the flow coordinate are asked for separately (level_of, level_min_of,
// downstream_of): they are not needed to place things, and cost more.
#[derive(Clone, Copy)]
pub struct Hit {
    pub region: usize,
    pub cell: usize,
    pub piece: usize,
    pub dist: f64, // to the centreline
    pub cls: u8,
    pub half_width: f64,
    pub water: bool, // dist <= half_width
    pub dx: f64,     // unit flow direction
    pub dy: f64,
    pub road: bool,
    pub along: f64, // on a road cell: the distance from the road's centreline along the river
    pub side: f64,  // signed distance across, positive left of the flow
    pub k: usize,
    pub t: f64,
    pub seg_len: f64,
}

// A centreline for a lake's bay.
pub struct Line {
    pub pts: Vec<f64>,
    pub half_w: f64,
    pub out: bool,
}

#[derive(Clone, Copy)]
struct Raw {
    i: i32,
    j: i32,
    prev: Option<(i32, i32)>,
    next: Option<(i32, i32)>,
    cls: u8,
    taper: f64,
    road: bool,
    sea: bool,
    pass: Pass,
}

struct RawCells {
    at: KeyMap,
    cells: Vec<Vec<Raw>>,
    cross_at: KeyMap,
    crossings: Vec<(i32, i32, u8)>,
}

impl RawCells {
    // `larger`: a crossing takes the larger class (the reaches); else the first stays (the spawn stream and brook).
    fn add(&mut self, p: Raw, larger: bool) {
        let kk = ck(p.i, p.j);
        let at = match self.at.get(kk) {
            Some(a) => a as usize,
            None => {
                self.at.set(kk, self.cells.len() as u32);
                self.cells.push(Vec::new());
                self.cells.len() - 1
            }
        };
        self.cells[at].push(p);
        if p.road {
            match self.cross_at.get(kk) {
                Some(c) => {
                    if larger && p.cls > self.crossings[c as usize].2 {
                        self.crossings[c as usize] = (p.i, p.j, p.cls);
                    }
                }
                None => {
                    self.cross_at.set(kk, self.crossings.len() as u32);
                    self.crossings.push((p.i, p.j, p.cls));
                }
            }
        }
    }
}

fn poly_length(pts: &Vec<f64>) -> f64 {
    let mut s = 0.0;
    let mut q = 2;
    while q < pts.len() {
        s += js_hypot(pts[q] - pts[q - 2], pts[q + 1] - pts[q - 1]);
        q += 2;
    }
    s
}

// Appends the points of a piece to a line, without repeating the first.
fn extend(pts: &mut Vec<f64>, g: &[f64; PTS]) {
    let from = if pts.len() > 0 { 2 } else { 0 };
    for q in from..PTS {
        pts.push(g[q]);
    }
}

fn reversed(pts: &Vec<f64>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    let mut q = pts.len();
    while q >= 2 {
        q -= 2;
        out.push(pts[q]);
        out.push(pts[q + 1]);
    }
    out
}

fn same_cell(a: Option<(i32, i32)>, b: Option<(i32, i32)>) -> bool {
    match a {
        Some(p) => match b {
            Some(q) => p.0 == q.0 && p.1 == q.1,
            None => false,
        },
        None => b.is_none(),
    }
}

fn same_way(a: &Raw, b: &Piece) -> bool {
    same_cell(a.prev, b.prev) && same_cell(a.next, b.next)
}

impl Rivers {
    // The index in `regions` of the pieces of region (rx, ry), made on first ask.
    pub fn data(&mut self, rx: i32, ry: i32) -> usize {
        let key = rk(rx, ry);
        if let Some(at) = self.region_at.get(key) {
            return at as usize;
        }
        let d = self.build_data(rx, ry);
        self.region_at.set(key, self.regions.len() as u32);
        self.regions.push(d);
        self.regions.len() - 1
    }

    fn in_region(i: i32, j: i32, rx: i32, ry: i32) -> bool {
        ((i as f64) * OMT / REGION).floor() as i32 == rx && ((j as f64) * OMT / REGION).floor() as i32 == ry
    }

    fn build_data(&mut self, rx: i32, ry: i32) -> RegionData {
        let mut raw = RawCells { at: KeyMap::new(), cells: Vec::new(), cross_at: KeyMap::new(), crossings: Vec::new() };
        let mut d = RegionData { rx: rx, ry: ry, at: KeyMap::new(), cells: Vec::new(), end: None, lake: None, lake_level: 0.0, mouths: Vec::new(), crossings: Vec::new(), river_lake: None };
        // a reach holds cells within the box of its downstream node
        for qy in (ry - DATA_REACH)..(ry + DATA_REACH + 1) {
            for qx in (rx - DATA_REACH)..(rx + DATA_REACH + 1) {
                let r = self.reach(qx, qy);
                if self.reaches[r].end.is_some() && qx == rx && qy == ry {
                    d.end = self.reaches[r].end;
                    d.lake = self.lake_at(rx, ry);
                    if d.lake.is_some() {
                        d.lake_level = self.level(rx, ry);
                    }
                }
                let n = self.reaches[r].cells.len();
                if n == 0 {
                    continue;
                }
                let cells = self.reaches[r].cells.clone();
                let cls_at = self.reaches[r].cls_at.clone();
                let after = self.reaches[r].after;
                let to_sea = self.reaches[r].to_sea;
                let head_drawn = self.reaches[r].arrive > 0;
                let last = n - 1;
                for k in 0..n {
                    let (i, j) = cells[k];
                    if !Rivers::in_region(i, j, rx, ry) {
                        continue;
                    }
                    if k == 0 && head_drawn {
                        continue; // the node cell is drawn by the reaches that arrive there
                    }
                    let prev = if k == 0 { None } else { Some(cells[k - 1]) };
                    let next = if k == last { after } else { Some(cells[k + 1]) };
                    let road = self.ground.is_road(i, j);
                    let taper = self.taper_of(i, j, prev, next);
                    raw.add(Raw { i: i, j: j, prev: prev, next: next, cls: cls_at[k], taper: taper, road: road, sea: to_sea && k == last, pass: Pass { kind: PASS_REACH, qx: qx, qy: qy, k: k } }, true);
                }
            }
        }
        // the stream out of the spawn lake
        if let Some(s) = self.spawn_stream() {
            let last = s.cells.len() - 1;
            for k in s.first..s.cells.len() {
                let (i, j) = s.cells[k];
                if !Rivers::in_region(i, j, rx, ry) {
                    continue;
                }
                let prev = if k == 0 { None } else { Some(s.cells[k - 1]) };
                let next = if k == last { s.after } else { Some(s.cells[k + 1]) };
                let road = self.ground.is_road(i, j);
                let taper = self.taper_of(i, j, prev, next);
                raw.add(Raw { i: i, j: j, prev: prev, next: next, cls: STREAM, taper: taper, road: road, sea: s.to_sea && k == last, pass: Pass { kind: PASS_SPAWN, qx: 0, qy: 0, k: k } }, false);
            }
        }
        // the brook into the spawn lake
        if let Some(b) = self.spawn_brook() {
            let last = b.cells.len() - 1;
            for k in 0..b.cells.len() {
                let (i, j) = b.cells[k];
                if !Rivers::in_region(i, j, rx, ry) {
                    continue;
                }
                let prev = if k == 0 { None } else { Some(b.cells[k - 1]) };
                let next = if k == last { b.after } else { Some(b.cells[k + 1]) };
                let road = self.ground.is_road(i, j);
                let taper = self.taper_of(i, j, prev, next);
                raw.add(Raw { i: i, j: j, prev: prev, next: next, cls: BROOK, taper: taper, road: road, sea: b.to_sea && k == last, pass: Pass { kind: PASS_BROOK, qx: 0, qy: 0, k: k } }, false);
            }
        }
        for c in 0..raw.cells.len() {
            // the passes that go the same way (same cell before and after) are one piece
            let mut uniq: Vec<Piece> = Vec::new();
            for n in 0..raw.cells[c].len() {
                let p = raw.cells[c][n];
                let mut found = false;
                for u in 0..uniq.len() {
                    if same_way(&p, &uniq[u]) {
                        // the flow coordinate follows the widest pass (the trunk)
                        if p.cls > uniq[u].cls && p.pass.kind == PASS_REACH {
                            uniq[u].down_pass = Some(p.pass);
                        }
                        if p.cls > uniq[u].cls {
                            uniq[u].cls = p.cls;
                        }
                        uniq[u].shared += 1;
                        uniq[u].passes.push(p.pass);
                        found = true;
                        break;
                    }
                }
                if !found {
                    uniq.push(Piece {
                        i: p.i,
                        j: p.j,
                        prev: p.prev,
                        next: p.next,
                        cls: p.cls,
                        taper: p.taper,
                        road: p.road,
                        shared: 1,
                        sea_out: p.sea,
                        passes: vec![p.pass],
                        down_pass: None,
                        half_w: 0.0,
                        pts: Vec::new(),
                        len: 0.0,
                        mouth: false,
                        levels: Vec::new(),
                        arc: Vec::new(),
                    });
                }
            }
            let mut out: Vec<Piece> = Vec::new();
            for u in 0..uniq.len() {
                let mut p = uniq[u].clone();
                p.half_w = WIDTH[p.cls as usize] / 2.0;
                let g = self.piece_geometry(p.i, p.j, p.prev, p.next, p.cls, p.taper);
                extend(&mut p.pts, &g);
                p.len = poly_length(&p.pts);
                // a piece that runs into the sea stops at the shore
                let mut wet_point = p.sea_out;
                let mut q = 0;
                while q < p.pts.len() && !wet_point {
                    wet_point = self.coast.distance(p.pts[q], p.pts[q + 1]) < 0.0;
                    q += 2;
                }
                if wet_point {
                    let mut kept: Vec<f64> = Vec::new();
                    let mut q = 0;
                    while q < p.pts.len() {
                        if self.coast.distance(p.pts[q], p.pts[q + 1]) < 0.0 {
                            if kept.len() > 0 {
                                let mut lo = (kept[kept.len() - 2], kept[kept.len() - 1]);
                                let mut hi = (p.pts[q], p.pts[q + 1]);
                                for _ in 0..14 {
                                    let m = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
                                    if self.coast.distance(m.0, m.1) < 0.0 {
                                        hi = m;
                                    } else {
                                        lo = m;
                                    }
                                }
                                kept.push(lo.0);
                                kept.push(lo.1);
                                p.mouth = true;
                                d.mouths.push((lo.0, lo.1, p.cls));
                            }
                            break;
                        }
                        kept.push(p.pts[q]);
                        kept.push(p.pts[q + 1]);
                        q += 2;
                    }
                    p.pts = kept;
                    if p.pts.len() < 4 {
                        continue;
                    }
                }
                out.push(p);
            }
            if out.len() > 0 {
                let (i, j) = (raw.cells[c][0].i, raw.cells[c][0].j);
                d.at.set(ck(i, j), d.cells.len() as u32);
                d.cells.push(CellPieces { i: i, j: j, pieces: out });
            }
        }
        d.crossings = raw.crossings;
        d.river_lake = self.river_lakes_in(rx, ry);
        d
    }

    // ---- point lookup ----

    // The nearest point of the pieces of cell (i, j) to (x, y). With `all`, every one within its valley (or `reach`) goes into `list`; else
    // the one with the lowest score stays in `best`.
    fn near_cell(&mut self, x: f64, y: f64, i: i32, j: i32, reach: f64, best: &mut Option<Hit>, score: &mut f64, all: bool, list: &mut Vec<Hit>) {
        let rx = ((i as f64) * OMT / REGION).floor() as i32;
        let ry = ((j as f64) * OMT / REGION).floor() as i32;
        let r = self.data(rx, ry);
        let c = match self.regions[r].at.get(ck(i, j)) {
            Some(c) => c as usize,
            None => return,
        };
        let pieces = &self.regions[r].cells[c].pieces;
        for n in 0..pieces.len() {
            let p = &pieces[n];
            let mut pd = f64::INFINITY;
            let mut found = false;
            let mut seg = (0.0, 0.0, 0.0, 0usize, 0.0); // vx, vy, L2, q, t
            let mut q = 0;
            while q + 3 < p.pts.len() {
                let ax = p.pts[q];
                let ay = p.pts[q + 1];
                let vx = p.pts[q + 2] - ax;
                let vy = p.pts[q + 3] - ay;
                let l2 = vx * vx + vy * vy;
                let mut t = if l2 != 0.0 { ((x - ax) * vx + (y - ay) * vy) / l2 } else { 0.0 };
                t = if t < 0.0 { 0.0 } else if t > 1.0 { 1.0 } else { t };
                let px = ax + vx * t - x;
                let py = ay + vy * t - y;
                let d2 = px * px + py * py;
                if d2 < pd {
                    pd = d2;
                    seg = (vx, vy, l2, q, t);
                    found = true;
                }
                q += 2;
            }
            if !found {
                continue;
            }
            let d = pd.sqrt();
            let within = d <= max2(reach, VALLEY_HALF[p.cls as usize]);
            let (vx, vy, l2, q, t) = seg;
            let mut len = l2.sqrt();
            if len == 0.0 {
                len = 1.0;
            }
            let dx = vx / len;
            let dy = vy / len;
            let ax = p.pts[q];
            let ay = p.pts[q + 1];
            let hit = Hit {
                region: r,
                cell: c,
                piece: n,
                dist: d,
                cls: p.cls,
                half_width: p.half_w,
                water: p.half_w > 0.0 && d <= p.half_w,
                dx: dx,
                dy: dy,
                road: p.road,
                along: if p.road { ((x - (p.i as f64) * OMT) * dx + (y - (p.j as f64) * OMT) * dy).abs() } else { f64::INFINITY },
                side: if dx * (y - ay) - dy * (x - ax) >= 0.0 { d } else { -d },
                k: q / 2,
                t: t,
                seg_len: len,
            };
            if all {
                if within {
                    list.push(hit);
                }
            } else {
                // a piece with water whose valley holds the point wins over a dry valley; among those the nearest water's edge
                let e = if p.half_w > 0.0 && within { d - p.half_w - 1e6 } else { d };
                if e < *score {
                    *score = e;
                    *best = Some(hit);
                }
            }
        }
    }

    // riverNear(seed, x, y, reach): the river within `reach` of the point or whose valley holds it, whichever is wider.
    pub fn river_near(&mut self, x: f64, y: f64, reach: f64) -> Option<Hit> {
        let i0 = js_round(x / OMT) as i32;
        let j0 = js_round(y / OMT) as i32;
        let mut best: Option<Hit> = None;
        let mut score = f64::INFINITY;
        let mut none: Vec<Hit> = Vec::new();
        for dj in -1..2 {
            for di in -1..2 {
                self.near_cell(x, y, i0 + di, j0 + dj, reach, &mut best, &mut score, false, &mut none);
            }
        }
        match best {
            Some(h) => {
                if h.dist > max2(reach, VALLEY_HALF[h.cls as usize]) {
                    None
                } else {
                    Some(h)
                }
            }
            None => None,
        }
    }

    // riverAt(seed, x, y): the river whose valley holds the point.
    pub fn river_at(&mut self, x: f64, y: f64) -> Option<Hit> {
        self.river_near(x, y, 0.0)
    }

    // Every piece whose valley (or reach) holds the point (the original carves them all into the ground).
    pub fn river_all(&mut self, x: f64, y: f64, reach: f64) -> Vec<Hit> {
        let i0 = js_round(x / OMT) as i32;
        let j0 = js_round(y / OMT) as i32;
        let n = if reach > 600.0 { 2 } else { 1 };
        let mut out: Vec<Hit> = Vec::new();
        let mut best: Option<Hit> = None;
        let mut score = f64::INFINITY;
        for dj in -n..(n + 1) {
            for di in -n..(n + 1) {
                self.near_cell(x, y, i0 + di, j0 + dj, reach, &mut best, &mut score, true, &mut out);
            }
        }
        out
    }

    // A piece's level per point: the lowest of its passes' levels, and 0 at a mouth.
    fn piece_levels(&mut self, r: usize, c: usize, n: usize) {
        if self.regions[r].cells[c].pieces[n].levels.len() > 0 {
            return;
        }
        let keep = self.regions[r].cells[c].pieces[n].pts.len() / 2;
        let passes = self.regions[r].cells[c].pieces[n].passes.clone();
        let mouth = self.regions[r].cells[c].pieces[n].mouth;
        let mut lv = vec![f64::INFINITY; keep];
        for a in 0..passes.len() {
            let p = passes[a];
            let mut src = [f64::INFINITY; 13];
            if p.kind == PASS_SPAWN {
                if self.spawn_levels() {
                    src = self.spawn_levels_value[p.k];
                }
            } else if p.kind == PASS_BROOK {
                if self.spawn_brook_levels() {
                    src = self.brook_levels_value[p.k];
                }
            } else if let Some(l) = self.reach_levels(p.qx, p.qy) {
                src = self.levels[l][p.k];
            }
            for q in 0..keep {
                lv[q] = min2(lv[q], src[q]);
            }
        }
        if mouth {
            lv[keep - 1] = 0.0; // the point bisected onto the shore
        }
        self.regions[r].cells[c].pieces[n].levels = lv;
    }

    // The levels of piece n of cell c of region r (an index into `regions`), one per point.
    pub fn levels_of_piece(&mut self, r: usize, c: usize, n: usize) -> Vec<f64> {
        self.piece_levels(r, c, n);
        self.regions[r].cells[c].pieces[n].levels.clone()
    }

    // The water's level at a hit.
    pub fn level_of(&mut self, h: &Hit) -> f64 {
        self.piece_levels(h.region, h.cell, h.piece);
        let lv = &self.regions[h.region].cells[h.cell].pieces[h.piece].levels;
        lv[h.k] + (lv[h.k + 1] - lv[h.k]) * h.t
    }

    // The lowest level of the hit's piece.
    pub fn level_min_of(&mut self, h: &Hit) -> f64 {
        self.piece_levels(h.region, h.cell, h.piece);
        let lv = &self.regions[h.region].cells[h.cell].pieces[h.piece].levels;
        let mut m = f64::INFINITY;
        for q in 0..lv.len() {
            if lv[q] < m {
                m = lv[q];
            }
        }
        m
    }

    // Per reach, where each drawn piece starts in the stretched river-space coordinate and how long it is in it.
    fn reach_arc(&mut self, rx: i32, ry: i32) -> usize {
        let key = rk(rx, ry) * 4;
        if let Some(a) = self.arc_at.get(key) {
            return a as usize;
        }
        let r = self.reach(rx, ry);
        let cells = self.reaches[r].cells.clone();
        let cls_at = self.reaches[r].cls_at.clone();
        let after = self.reaches[r].after;
        let head = if self.reaches[r].arrive > 0 { 1 } else { 0 };
        let last = cells.len() - 1;
        let mut start = vec![0.0f64; cells.len()];
        let mut len = vec![0.0f64; cells.len()];
        let mut s = 0.0;
        for k in head..cells.len() {
            let (i, j) = cells[k];
            let prev = if k == 0 { None } else { Some(cells[k - 1]) };
            let next = if k == last { after } else { Some(cells[k + 1]) };
            let taper = self.taper_of(i, j, prev, next);
            let mut g: Vec<f64> = Vec::new();
            extend(&mut g, &self.piece_geometry(i, j, prev, next, cls_at[k], taper));
            start[k] = s;
            len[k] = poly_length(&g);
            s += len[k];
        }
        let periods = max2(1.0, js_round(s / FLOW_PERIOD));
        let stretch = periods * FLOW_PERIOD / (if s != 0.0 { s } else { 1.0 });
        for k in 0..cells.len() {
            start[k] *= stretch;
            len[k] *= stretch;
        }
        self.arc_at.set(key, self.arcs.len() as u32);
        self.arcs.push((start, len));
        self.arcs.len() - 1
    }

    // The same for the spawn stream (from its first drawn cell) and the spawn brook, not stretched.
    fn spawn_arc(&mut self, kind: u8) -> usize {
        let key = kind as u64; // rk is never this small
        if let Some(a) = self.arc_at.get(key) {
            return a as usize;
        }
        let mut cells: Vec<(i32, i32)> = Vec::new();
        let mut after = None;
        let mut first = 0;
        if kind == PASS_SPAWN {
            if let Some(s) = self.spawn_stream() {
                cells = s.cells;
                after = s.after;
                first = s.first;
            }
        } else if let Some(b) = self.spawn_brook() {
            cells = b.cells;
            after = b.after;
        }
        let cls = if kind == PASS_SPAWN { STREAM } else { BROOK };
        let mut start = vec![0.0f64; cells.len()];
        let mut len = vec![0.0f64; cells.len()];
        let mut t = 0.0;
        for k in first..cells.len() {
            let (i, j) = cells[k];
            let prev = if k == 0 { None } else { Some(cells[k - 1]) };
            let next = if k + 1 == cells.len() { after } else { Some(cells[k + 1]) };
            let taper = self.taper_of(i, j, prev, next);
            let mut g: Vec<f64> = Vec::new();
            extend(&mut g, &self.piece_geometry(i, j, prev, next, cls, taper));
            start[k] = t;
            len[k] = poly_length(&g);
            t += len[k];
        }
        self.arc_at.set(key, self.arcs.len() as u32);
        self.arcs.push((start, len));
        self.arcs.len() - 1
    }

    // The river-space coordinate the original draws its streaks in, at a hit (FLOW_PERIOD).
    pub fn downstream_of(&mut self, h: &Hit) -> f64 {
        if self.regions[h.region].cells[h.cell].pieces[h.piece].arc.len() == 0 {
            let p = &mut self.regions[h.region].cells[h.cell].pieces[h.piece];
            let mut arc = vec![0.0f64; p.pts.len() / 2];
            for q in 1..arc.len() {
                arc[q] = arc[q - 1] + js_hypot(p.pts[2 * q] - p.pts[2 * q - 2], p.pts[2 * q + 1] - p.pts[2 * q - 1]);
            }
            p.arc = arc;
        }
        let p = &self.regions[h.region].cells[h.cell].pieces[h.piece];
        let here = p.arc[h.k] + h.t * h.seg_len;
        let len = if p.len != 0.0 { p.len } else { 1.0 };
        // a piece shared with a reach takes the reach's coordinate; the spawn stream and brook alone run on their own arc
        let mut pass = p.passes[0];
        for a in 0..p.passes.len() {
            if p.passes[a].kind == PASS_REACH {
                pass = p.passes[a];
                break;
            }
        }
        if let Some(d) = p.down_pass {
            pass = d;
        }
        let a = if pass.kind == PASS_REACH { self.reach_arc(pass.qx, pass.qy) } else { self.spawn_arc(pass.kind) };
        self.arcs[a].0[pass.k] + self.arcs[a].1[pass.k] * min2(1.0, here / len)
    }

    // ---- centrelines for the bays of lakes ----

    // The rivers flowing into the tree end of region (rx, ry): each inflow's last cells as one centreline to the node's centre.
    pub fn inflow_lines(&mut self, rx: i32, ry: i32) -> Vec<Line> {
        let mut out: Vec<Line> = Vec::new();
        let inflows = self.inflows_of(rx, ry);
        for n in 0..inflows.len() {
            let r = self.reach(inflows[n].0, inflows[n].1);
            if self.reaches[r].cells.len() == 0 || self.reaches[r].cls == DRY || self.reaches[r].join_at > 0 {
                continue;
            }
            let cells = self.reaches[r].cells.clone();
            let cls_at = self.reaches[r].cls_at.clone();
            let cls = self.reaches[r].cls;
            let head = if self.reaches[r].arrive > 0 { 1 } else { 0 };
            let last = cells.len() - 1;
            let mut from = if last + 1 > INFLOW_CELLS { last + 1 - INFLOW_CELLS } else { 0 };
            if head > from {
                from = head;
            }
            let mut pts: Vec<f64> = Vec::new();
            for k in from..cells.len() {
                let (i, j) = cells[k];
                let prev = if k == 0 { None } else { Some(cells[k - 1]) };
                let next = if k == last { None } else { Some(cells[k + 1]) };
                let taper = self.taper_of(i, j, prev, next);
                let g = self.piece_geometry(i, j, prev, next, cls_at[k], taper);
                extend(&mut pts, &g);
            }
            out.push(Line { pts: pts, half_w: WIDTH[cls as usize] / 2.0, out: false });
        }
        out
    }

    // A reach's centreline over its cells k0..k1.
    fn line_of(&mut self, r: usize, k0: usize, k1: usize) -> Vec<f64> {
        let cells = self.reaches[r].cells.clone();
        let cls_at = self.reaches[r].cls_at.clone();
        let after = self.reaches[r].after;
        let last = cells.len() - 1;
        let mut pts: Vec<f64> = Vec::new();
        let mut k = k0;
        while k <= last && k <= k1 {
            let (i, j) = cells[k];
            let prev = if k == 0 { None } else { Some(cells[k - 1]) };
            let next = if k == last { after } else { Some(cells[k + 1]) };
            let taper = self.taper_of(i, j, prev, next);
            let g = self.piece_geometry(i, j, prev, next, cls_at[k], taper);
            extend(&mut pts, &g);
            k += 1;
        }
        pts
    }

    // The river through the lake on a river of region (rx, ry), as two lines that end inside it: from upstream and (reversed) downstream.
    pub fn river_lake_lines(&mut self, rx: i32, ry: i32) -> Vec<Line> {
        let l = match self.river_lakes_in(rx, ry) {
            Some(l) => l,
            None => return Vec::new(),
        };
        let r = self.reach(l.reach.0, l.reach.1);
        let half_w = WIDTH[self.reaches[r].cls_at[l.cell] as usize] / 2.0;
        let k0 = if l.cell >= 4 { l.cell - 4 } else { 0 };
        let into = self.line_of(r, k0, l.cell);
        let out = self.line_of(r, l.cell, l.cell + 4);
        vec![Line { pts: into, half_w: half_w, out: false }, Line { pts: reversed(&out), half_w: half_w, out: true }]
    }

    fn spawn_line(&mut self, cells: &Vec<(i32, i32)>, after: Option<(i32, i32)>, cls: u8, k1: usize) -> Vec<f64> {
        let mut pts: Vec<f64> = Vec::new();
        let last = cells.len() - 1;
        let mut k = 0;
        while k <= last && k <= k1 {
            let prev = if k == 0 { None } else { Some(cells[k - 1]) };
            let next = if k < last { Some(cells[k + 1]) } else { after };
            let g = self.piece_geometry(cells[k].0, cells[k].1, prev, next, cls, 1.0);
            extend(&mut pts, &g);
            k += 1;
        }
        pts
    }

    // The spawn stream (out of the lake, reversed so that it ends inside) and the spawn brook into it, for the spawn lake's bays.
    pub fn spawn_lake_lines(&mut self) -> Vec<Line> {
        let mut out: Vec<Line> = Vec::new();
        let s = self.spawn_stream();
        let b = self.spawn_brook();
        if let Some(s) = s {
            if s.lake.is_some() {
                let pts = self.spawn_line(&s.cells, s.after, STREAM, s.first + 4);
                out.push(Line { pts: reversed(&pts), half_w: WIDTH[STREAM as usize] / 2.0, out: true });
            }
        }
        if let Some(b) = b {
            if b.lake.is_some() {
                let pts = self.spawn_line(&b.cells, None, BROOK, b.cells.len() - 1);
                out.push(Line { pts: pts, half_w: WIDTH[BROOK as usize] / 2.0, out: false });
            }
        }
        out
    }
}
