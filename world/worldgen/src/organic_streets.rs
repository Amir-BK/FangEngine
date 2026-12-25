// worldgen::organic_streets - organic-streets.js of the game: the street layout of an organic town (pure, no rendering).
// The roads from outside flow in as the main streets; side streets then grow from them one step at a time under local
// rules (cross a street and join it, join one close ahead, keep a block's depth from a street alongside), and a
// finishing pass gives every loose end a destination: it is joined to a street or another loose end, kept as a court
// long enough for houses, or cut back. No street crosses another without a junction, joins one at a sharp angle, turns a
// corner away from a junction or ends in the open.
//
// Coordinates are local to the town centre (0, 0), in game units. A gate is where a road from outside stops: x, y, and the
// unit direction dx, dy into town. `limit` is the radius of the town's land (1950 hamlet, 3050 village, 4450 town in the
// game); `urban` the radius inside which a road from outside has narrowed to the width of the street it becomes.
//
// How the JavaScript data model is mapped: a street, a cut (junction mark on a street) and a gate are entries of the
// Vecs `streets`, `cuts` and `gates` of the Layout and are named by their index. `ends` of a street hold gate indices
// (-1 for none). The JS `joints` Map (key "x,y") is a Vec of Joint in insertion order (a key is the pair of numbers),
// the street-piece `grid` Map is a dense array of cells, `marks` Maps are Vecs, and the Sets are Vecs searched linearly.
// Every operation on a number is the same IEEE operation in the same order as the JavaScript, and sin/cos/atan2/hypot/
// round are the V8 ones (organic_rng.rs), so the layout agrees with the JavaScript to the last bit.
//
// Known differences from the JS: where the JS would throw (no gate and no spoke; no street to join a road to) this
// returns what it has; and the piece grid covers cells -128..127 of 600 units (+-76,800) around the centre.

use crate::organic_rng::{js_atan2, js_cos, js_hypot, js_round, js_sin, Mulberry};

const PI: f64 = 3.141592653589793;
const TAU: f64 = 6.283185307179586;
const SAMPLE: f64 = 60.0; // spacing of the points a curve is built from
const JOIN_GAP: f64 = 1100.0; // two junctions on one street are the same point or at least this far apart
const MIN_JOIN_ANGLE: f64 = 1.0122909661567112; // 58 degrees
const END_REACH: f64 = 650.0; // "near its own ends"
const NEAR_END_GAP: f64 = 280.0; // even there, a street keeps this far from one it has no junction with
const PIECE: f64 = 420.0; // longest segment
const PIECE_TURN: f64 = 0.26; // largest bend at a segment end (rad)
const TAPER: f64 = 220.0; // length of each width step where a wide road narrows into the main street
const CORNER: f64 = 600.0; // how far back along its two streets a corner is rounded (less where a junction is nearer)
const CORNER_MIN: f64 = 150.0;
const STRAIGHT: f64 = 3.0543261909900763; // 175 degrees: two arms at a wider angle than this carry on as one street
const STEP: f64 = 200.0; // a growing street's step
const LOOK: f64 = 800.0; // how far ahead a growing street looks for a street to join
const GROWN_MIN: f64 = 700.0; // a grown street shorter than this is not worth a junction
const CELL: f64 = 600.0; // grid the street pieces are looked up in
pub const COURT_MIN: f64 = 1300.0; // a dead end this long fits 3 house lots (480 wide) beside it, clear of its junction
const COURT_MAX: f64 = 2400.0;
const GRID_HALF: i64 = 128; // the piece grid covers cells -128..127 in each direction
const GRID_N: i64 = 256;

// Road classes (the keys of ROAD_WIDTHS of organic-roads.js).
pub const HIGHWAY: i32 = 0;
pub const MAIN: i32 = 1;
pub const SIDE: i32 = 2;
pub const CLOSE: i32 = 3;
pub const COUNTRY: i32 = 4;
pub const RURAL: i32 = 5;
pub const DIRT: i32 = 6;

pub fn road_width(cls: i32) -> f64 {
    if cls == HIGHWAY {
        600.0
    } else if cls == MAIN {
        420.0
    } else if cls == CLOSE {
        300.0
    } else if cls == DIRT {
        160.0
    } else {
        340.0
    }
}

pub fn class_name(cls: i32) -> &'static str {
    if cls == HIGHWAY {
        "highway"
    } else if cls == MAIN {
        "main"
    } else if cls == SIDE {
        "side"
    } else if cls == CLOSE {
        "close"
    } else if cls == COUNTRY {
        "country"
    } else if cls == RURAL {
        "rural"
    } else {
        "dirt"
    }
}

pub fn class_from_name(s: &str) -> i32 {
    if s == "highway" {
        HIGHWAY
    } else if s == "main" {
        MAIN
    } else if s == "side" {
        SIDE
    } else if s == "close" {
        CLOSE
    } else if s == "country" {
        COUNTRY
    } else if s == "rural" {
        RURAL
    } else {
        DIRT
    }
}

#[derive(Clone, Copy)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

// A point on a path with the heading of the piece it is on.
#[derive(Clone, Copy)]
pub struct PtA {
    pub x: f64,
    pub y: f64,
    pub a: f64,
}

// Where a road from outside stops. The caller gives x, y, dx, dy, cls; `a` (the bearing from the centre) and `real`
// (a road that exists, rather than one the layout made up) are filled in by the layout.
#[derive(Clone, Copy)]
pub struct Gate {
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub cls: i32,
    pub a: f64,
    pub real: bool,
}

impl Gate {
    pub fn new(x: f64, y: f64, dx: f64, dy: f64, cls: i32) -> Gate {
        Gate { x: x, y: y, dx: dx, dy: dy, cls: cls, a: 0.0, real: true }
    }
}

// pts, and s[k] = the distance along them to pts[k].
pub struct Path {
    pub pts: Vec<Pt>,
    pub s: Vec<f64>,
    pub length: f64,
}

// A junction mark on a street: at distance s along it, at the point x, y.
pub struct Cut {
    pub street: usize,
    pub s: f64,
    pub x: f64,
    pub y: f64,
}

// A street: its path, class, the gates at s = 0 and s = length (-1 for none), its cuts (indices into Layout.cuts, in the
// order made), the part lo..hi of the path that is built, and whether it has been dropped.
pub struct Street {
    pub path: Path,
    pub cls: i32,
    pub ends: [i32; 2],
    pub cuts: Vec<usize>,
    pub lo: f64,
    pub hi: f64,
    pub dead: bool,
    pub v: i32,
}

// A built piece of road between two points, w wide.
#[derive(Clone, Copy)]
pub struct Seg {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub w: f64,
    pub cls: i32,
}

// One side (-1 / 1) of a run of street between the side roads that leave on that side.
pub struct Frontage {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub w: f64,
    pub cls: i32,
    pub side: i32,
    pub pts: Vec<Pt>,
}

// The result and, with it, the whole state of the layout. A caller reads `segments` (the built streets, as straight
// pieces), `approaches` (the roads from outside, from the gate to where the built-up part begins), `frontages`, and
// `courts` (the far ends of the dead ends kept as courts). `streets` / `cuts` / `gates` are the net behind them.
pub struct Layout {
    pub segments: Vec<Seg>,
    pub approaches: Vec<Seg>,
    pub frontages: Vec<Frontage>,
    pub courts: Vec<Pt>,
    pub gates: Vec<Gate>,
    pub streets: Vec<Street>,
    pub cuts: Vec<Cut>,
    joints: Vec<Joint>,
    cells: Vec<Vec<usize>>,
    pieces: Vec<Piece>,
    stamp: i64,
    queue: Vec<Branch>,
    rng: Mulberry,
    limit: f64,
    open_ends: bool,
    town: bool,
    hamlet: bool,
    reach: f64,
    block: f64,
    par: f64,
    max_gen: i32,
}

// All the cuts at one point, in the order they were made.
struct Joint {
    x: f64,
    y: f64,
    cuts: Vec<usize>,
}

// The piece from pts[k - 1] to pts[k] of the street's path number v.
struct Piece {
    street: usize,
    k: usize,
    v: i32,
    seen: i64,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

struct Near {
    street: usize,
    a: Pt,
    b: Pt,
    s0: f64,
    s1: f64,
}

// A street leaving a junction: its heading, the way along it (+1 / -1) and its cut.
struct Arm {
    a: f64,
    street: usize,
    dir: f64,
    cut: usize,
}

struct Junction {
    s: f64,
    x: f64,
    y: f64,
    fresh: bool,
    street: usize,
    heading: f64,
}

struct Joined {
    pts: Vec<Pt>,
    j: Junction,
}

struct Branch {
    street: usize,
    s: f64,
    side: f64,
    gen: i32,
    pri: f64,
}

struct Found {
    d: f64,
    street: usize,
    s: f64,
}

struct Mark {
    s: f64,
    x: f64,
    y: f64,
}

struct Outer {
    from: f64,
    to: f64,
    w: f64,
    cls: i32,
}

struct Run {
    pts: Vec<Pt>,
    w: f64,
    cls: i32,
    from: f64,
    to: f64,
}

// ---- small maths ----

fn ang_diff(a: f64, b: f64) -> f64 {
    js_atan2(js_sin(a - b), js_cos(a - b)).abs()
}

fn along(p: Pt, a: f64, d: f64) -> Pt {
    Pt { x: p.x + js_cos(a) * d, y: p.y + js_sin(a) * d }
}

fn dist(a: Pt, b: Pt) -> f64 {
    js_hypot(b.x - a.x, b.y - a.y)
}

fn snap90(a: f64) -> f64 {
    js_round(a / (PI / 2.0)) * (PI / 2.0)
}

fn bezier(p0: Pt, p1: Pt, p2: Pt, p3: Pt) -> Vec<Pt> {
    let mut n = ((dist(p0, p1) + dist(p1, p2) + dist(p2, p3)) / SAMPLE).ceil();
    if n < 6.0 {
        n = 6.0;
    }
    let mut out: Vec<Pt> = Vec::new();
    let count = n as usize;
    for i in 0..(count + 1) {
        let t = (i as f64) / n;
        let m = 1.0 - t;
        let a = m * m * m;
        let b = 3.0 * m * m * t;
        let c = 3.0 * m * t * t;
        let d = t * t * t;
        out.push(Pt { x: a * p0.x + b * p1.x + c * p2.x + d * p3.x, y: a * p0.y + b * p1.y + c * p2.y + d * p3.y });
    }
    out
}

// A smooth curve from `a`, leaving at heading `ha`, to `b`, where `hb` points back out of `b` into the curve.
fn curve(a: Pt, ha: f64, b: Pt, hb: f64, reach: f64) -> Vec<Pt> {
    let d = dist(a, b);
    bezier(a, along(a, ha, d * reach), along(b, hb, d * reach), b)
}

fn path_s(pts: &[Pt]) -> Vec<f64> {
    let mut s: Vec<f64> = Vec::new();
    s.push(0.0);
    for i in 1..pts.len() {
        let prev = s[i - 1];
        s.push(prev + dist(pts[i - 1], pts[i]));
    }
    s
}

fn make_path(pts: Vec<Pt>) -> Path {
    let s = path_s(&pts);
    let length = s[s.len() - 1];
    Path { pts: pts, s: s, length: length }
}

fn at(path: &Path, v: f64) -> PtA {
    let mut lo: usize = 0;
    let mut hi: usize = path.s.len() - 1;
    while hi - lo > 1 {
        let mid = (lo + hi) >> 1;
        if path.s[mid] <= v {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let a = path.pts[lo];
    let b = path.pts[hi];
    let mut den = path.s[hi] - path.s[lo];
    if den == 0.0 {
        den = 1.0;
    }
    let t = ((v - path.s[lo]) / den).min(1.0).max(0.0);
    PtA { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t, a: js_atan2(b.y - a.y, b.x - a.x) }
}

fn point_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    let vx = b.x - a.x;
    let vy = b.y - a.y;
    let l2 = vx * vx + vy * vy;
    let t = if l2 > 1e-9 { (((p.x - a.x) * vx + (p.y - a.y) * vy) / l2).min(1.0).max(0.0) } else { 0.0 };
    js_hypot(p.x - a.x - vx * t, p.y - a.y - vy * t)
}

fn segments_cross(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<Pt> {
    if a.x.max(b.x) + 1.0e-9 < c.x.min(d.x) || c.x.max(d.x) + 1.0e-9 < a.x.min(b.x) {
        return None;
    }
    if a.y.max(b.y) + 1.0e-9 < c.y.min(d.y) || c.y.max(d.y) + 1.0e-9 < a.y.min(b.y) {
        return None;
    }
    let den = (b.x - a.x) * (d.y - c.y) - (b.y - a.y) * (d.x - c.x);
    if den.abs() < 1e-9 {
        return None;
    }
    let t = ((c.x - a.x) * (d.y - c.y) - (c.y - a.y) * (d.x - c.x)) / den;
    let u = ((c.x - a.x) * (b.y - a.y) - (c.y - a.y) * (b.x - a.x)) / den;
    if t >= 0.0 && t <= 1.0 && u >= 0.0 && u <= 1.0 {
        Some(Pt { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t })
    } else {
        None
    }
}

// The smallest radius a curve turns at.
fn tightest(pts: &[Pt]) -> f64 {
    let mut best = f64::INFINITY;
    let mut i = 2;
    while i < pts.len() {
        let a = pts[i - 2];
        let b = pts[i - 1];
        let c = pts[i];
        let turn = ang_diff(js_atan2(b.y - a.y, b.x - a.x), js_atan2(c.y - b.y, c.x - b.x));
        if turn > 1e-4 {
            let r = (dist(a, b) + dist(b, c)) / 2.0 / turn;
            if r < best {
                best = r;
            }
        }
        i += 2;
    }
    best
}

// How much a curve turns one way and then back: 0 for a plain bend, large for a wiggle.
fn wiggle(pts: &[Pt]) -> f64 {
    let mut total = 0.0;
    let mut net = 0.0;
    let mut prev = 0.0;
    let mut have = false;
    for i in 1..pts.len() {
        let a = js_atan2(pts[i].y - pts[i - 1].y, pts[i].x - pts[i - 1].x);
        if have {
            let d = js_atan2(js_sin(a - prev), js_cos(a - prev));
            total += d.abs();
            net += d;
        }
        prev = a;
        have = true;
    }
    total - net.abs()
}

fn contains(v: &[usize], x: usize) -> bool {
    for i in 0..v.len() {
        if v[i] == x {
            return true;
        }
    }
    false
}

fn any_within(ends: &[Pt], p: Pt, r: f64) -> bool {
    for i in 0..ends.len() {
        if dist(ends[i], p) < r {
            return true;
        }
    }
    false
}

// JS `arr.splice(idx, 1)`, where an idx of -1 means the last element.
fn splice1(v: &mut Vec<usize>, idx: i64) {
    let n = v.len() as i64;
    let k = if idx < 0 { n + idx } else { idx };
    if k >= 0 && k < n {
        v.remove(k as usize);
    }
}

// ---- the net ----

fn cell_index(i: i64, j: i64) -> i64 {
    let a = i + GRID_HALF;
    let b = j + GRID_HALF;
    if a < 0 || a >= GRID_N || b < 0 || b >= GRID_N {
        return -1;
    }
    a * GRID_N + b
}

fn floor_cell(v: f64) -> i64 {
    (v / CELL).floor() as i64
}

fn index_street(l: &mut Layout, si: usize) {
    let v = l.streets[si].v;
    let n = l.streets[si].path.pts.len();
    for k in 1..n {
        let a = l.streets[si].path.pts[k - 1];
        let b = l.streets[si].path.pts[k];
        let x0 = a.x.min(b.x);
        let x1 = a.x.max(b.x);
        let y0 = a.y.min(b.y);
        let y1 = a.y.max(b.y);
        let pid = l.pieces.len();
        l.pieces.push(Piece { street: si, k: k, v: v, seen: 0, x0: x0, y0: y0, x1: x1, y1: y1 });
        let i0 = floor_cell(x0);
        let i1 = floor_cell(x1);
        let j0 = floor_cell(y0);
        let j1 = floor_cell(y1);
        let mut i = i0;
        while i <= i1 {
            let mut j = j0;
            while j <= j1 {
                let c = cell_index(i, j);
                if c >= 0 {
                    l.cells[c as usize].push(pid);
                }
                j += 1;
            }
            i += 1;
        }
    }
}

// Every built street piece whose cell touches the box and whose AABB overlaps it, once each, in the order the grid holds them.
fn near(l: &mut Layout, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Near> {
    l.stamp += 1;
    let mark = l.stamp;
    let mut found: Vec<usize> = Vec::new();
    let min_x = x0.min(x1);
    let max_x = x0.max(x1);
    let min_y = y0.min(y1);
    let max_y = y0.max(y1);
    let bx0 = min_x - 1.0e-9;
    let bx1 = max_x + 1.0e-9;
    let by0 = min_y - 1.0e-9;
    let by1 = max_y + 1.0e-9;
    let i0 = floor_cell(min_x);
    let i1 = floor_cell(max_x);
    let j0 = floor_cell(min_y);
    let j1 = floor_cell(max_y);
    let mut i = i0;
    while i <= i1 {
        let mut j = j0;
        while j <= j1 {
            let c = cell_index(i, j);
            if c >= 0 {
                let cell = &l.cells[c as usize];
                for e in 0..cell.len() {
                    let pid = cell[e];
                    let pc = &mut l.pieces[pid];
                    if pc.seen != mark {
                        pc.seen = mark;
                        if pc.x1 >= bx0 && pc.x0 <= bx1 && pc.y1 >= by0 && pc.y0 <= by1 {
                            found.push(pid);
                        }
                    }
                }
            }
            j += 1;
        }
        i += 1;
    }
    let mut out: Vec<Near> = Vec::new();
    for f in 0..found.len() {
        let pc = &l.pieces[found[f]];
        let st = &l.streets[pc.street];
        if st.dead || pc.v != st.v {
            continue;
        }
        let k = pc.k;
        if st.path.s[k] <= st.lo + 1.0 || st.path.s[k - 1] >= st.hi - 1.0 {
            continue;
        }
        out.push(Near { street: pc.street, a: st.path.pts[k - 1], b: st.path.pts[k], s0: st.path.s[k - 1], s1: st.path.s[k] });
    }
    out
}

fn find_joint(l: &Layout, x: f64, y: f64) -> Option<usize> {
    for i in 0..l.joints.len() {
        if l.joints[i].x == x && l.joints[i].y == y {
            return Some(i);
        }
    }
    None
}

fn add_cut(l: &mut Layout, street: usize, s: f64, x: f64, y: f64) -> usize {
    let id = l.cuts.len();
    l.cuts.push(Cut { street: street, s: s, x: x, y: y });
    l.streets[street].cuts.push(id);
    match find_joint(l, x, y) {
        Some(ji) => l.joints[ji].cuts.push(id),
        None => {
            let mut cs: Vec<usize> = Vec::new();
            cs.push(id);
            l.joints.push(Joint { x: x, y: y, cuts: cs });
        }
    }
    id
}

fn remove_cut(l: &mut Layout, street: usize, cut: usize) {
    let mut at_idx: i64 = -1;
    for i in 0..l.streets[street].cuts.len() {
        if l.streets[street].cuts[i] == cut {
            at_idx = i as i64;
            break;
        }
    }
    splice1(&mut l.streets[street].cuts, at_idx);
    let x = l.cuts[cut].x;
    let y = l.cuts[cut].y;
    if let Some(ji) = find_joint(l, x, y) {
        let mut idx: i64 = -1;
        for i in 0..l.joints[ji].cuts.len() {
            if l.joints[ji].cuts[i] == cut {
                idx = i as i64;
                break;
            }
        }
        splice1(&mut l.joints[ji].cuts, idx);
        if l.joints[ji].cuts.len() == 0 {
            l.joints.remove(ji);
        }
    }
}

// The streets leaving a junction point.
fn arms_at(l: &Layout, x: f64, y: f64) -> Vec<Arm> {
    let mut out: Vec<Arm> = Vec::new();
    if let Some(ji) = find_joint(l, x, y) {
        for e in 0..l.joints[ji].cuts.len() {
            let ci = l.joints[ji].cuts[e];
            let cut = &l.cuts[ci];
            let st = &l.streets[cut.street];
            if st.dead {
                continue;
            }
            if cut.s < st.hi - 1.0 {
                out.push(Arm { a: at(&st.path, cut.s + 1.0).a, street: cut.street, dir: 1.0, cut: ci });
            }
            if cut.s > st.lo + 1.0 {
                out.push(Arm { a: at(&st.path, cut.s - 1.0).a + PI, street: cut.street, dir: -1.0, cut: ci });
            }
        }
    }
    out
}

fn all_arms_on(arms: &[Arm], street: usize) -> bool {
    for i in 0..arms.len() {
        if arms[i].street != street {
            return false;
        }
    }
    true
}

fn add_street(l: &mut Layout, pts: Vec<Pt>, cls: i32, e0: i32, e1: i32) -> usize {
    let path = make_path(pts);
    let length = path.length;
    let id = l.streets.len();
    l.streets.push(Street { path: path, cls: cls, ends: [e0, e1], cuts: Vec::new(), lo: 0.0, hi: length, dead: false, v: 0 });
    index_street(l, id);
    id
}

fn drop_street(l: &mut Layout, si: usize) {
    let cuts = l.streets[si].cuts.clone();
    for i in 0..cuts.len() {
        remove_cut(l, si, cuts[i]);
    }
    l.streets[si].dead = true;
}

// A new path for a street (its cuts keep their distances).
fn repath(l: &mut Layout, si: usize, pts: Vec<Pt>) {
    l.streets[si].path = make_path(pts);
    l.streets[si].v += 1;
    index_street(l, si);
}

fn reverse(l: &mut Layout, si: usize) {
    let total = l.streets[si].path.length;
    let lo = l.streets[si].lo;
    let hi = l.streets[si].hi;
    l.streets[si].lo = total - hi;
    l.streets[si].hi = total - lo;
    for i in 0..l.streets[si].cuts.len() {
        let ci = l.streets[si].cuts[i];
        l.cuts[ci].s = total - l.cuts[ci].s;
    }
    let e0 = l.streets[si].ends[0];
    l.streets[si].ends[0] = l.streets[si].ends[1];
    l.streets[si].ends[1] = e0;
    let mut pts: Vec<Pt> = Vec::new();
    let mut k = l.streets[si].path.pts.len();
    while k > 0 {
        k -= 1;
        pts.push(l.streets[si].path.pts[k]);
    }
    repath(l, si, pts);
}

// The built points of a street between two distances along it.
fn slice(l: &Layout, si: usize, from: f64, to: f64) -> Vec<Pt> {
    let path = &l.streets[si].path;
    let mut out: Vec<Pt> = Vec::new();
    if from <= 0.0 {
        out.push(path.pts[0]);
    } else {
        let p = at(path, from);
        out.push(Pt { x: p.x, y: p.y });
    }
    for k in 0..path.pts.len() {
        if path.s[k] > from + 1.0 && path.s[k] < to - 1.0 {
            out.push(path.pts[k]);
        }
    }
    if to >= path.length {
        out.push(path.pts[path.pts.len() - 1]);
    } else {
        let p = at(path, to);
        out.push(Pt { x: p.x, y: p.y });
    }
    out
}

// ---- junctions ----

// The junction a new street would use at `s` of `street`: one already there within JOIN_GAP, else a new point (committed
// by `join`). None near a loose end or a gate.
fn junction_at(l: &Layout, si: usize, s: f64) -> Option<Junction> {
    let st = &l.streets[si];
    let mut best: i64 = -1;
    for i in 0..st.cuts.len() {
        let c = &l.cuts[st.cuts[i]];
        if c.s >= st.lo - 1.0 && c.s <= st.hi + 1.0 && (c.s - s).abs() < JOIN_GAP {
            if best < 0 || (c.s - s).abs() < (l.cuts[best as usize].s - s).abs() {
                best = st.cuts[i] as i64;
            }
        }
    }
    if best >= 0 {
        let b = &l.cuts[best as usize];
        return Some(Junction { s: b.s, x: b.x, y: b.y, fresh: false, street: si, heading: at(&st.path, b.s).a });
    }
    let m0 = if st.ends[0] >= 0 && l.gates[st.ends[0] as usize].real { 700.0 } else { 350.0 };
    let m1 = if st.ends[1] >= 0 && l.gates[st.ends[1] as usize].real { 700.0 } else { 350.0 };
    if s < st.lo + m0 || s > st.hi - m1 {
        return None;
    }
    let p = at(&st.path, s);
    Some(Junction { s: s, x: js_round(p.x), y: js_round(p.y), fresh: true, street: si, heading: p.a })
}

fn join(l: &mut Layout, j: &Junction) {
    if !j.fresh {
        return;
    }
    let st = &l.streets[j.street];
    for i in 0..st.cuts.len() {
        let c = &l.cuts[st.cuts[i]];
        if c.x == j.x && c.y == j.y {
            return;
        }
    }
    add_cut(l, j.street, j.s, j.x, j.y);
}

fn fits_junction(l: &Layout, j: &Junction, heading: f64) -> bool {
    if j.fresh {
        return ang_diff(heading, j.heading) >= MIN_JOIN_ANGLE && ang_diff(heading, j.heading + PI) >= MIN_JOIN_ANGLE;
    }
    let arms = arms_at(l, j.x, j.y);
    if arms.len() >= 4 {
        return false;
    }
    for i in 0..arms.len() {
        if ang_diff(arms[i].a, heading) < MIN_JOIN_ANGLE {
            return false;
        }
    }
    true
}

// A new curve is clear when it crosses no street, keeps `gap` from every street but the `hosts` it ends on away from its
// own ends, and near them still keeps off streets it has no junction with.
fn is_clear(l: &mut Layout, pts: &[Pt], gap: f64, ends: &[Pt], hosts: &[usize]) -> bool {
    for i in 1..pts.len() {
        let p = pts[i - 1];
        let q = pts[i];
        let found = near(l, p.x, p.y, q.x, q.y);
        for f in 0..found.len() {
            if let Some(x) = segments_cross(p, q, found[f].a, found[f].b) {
                if !any_within(ends, x, 90.0) {
                    return false;
                }
            }
        }
    }
    if gap == 0.0 {
        return true;
    }
    let s = path_s(pts);
    let length = s[s.len() - 1];
    let mut joined: Vec<usize> = Vec::new();
    for e in 0..ends.len() {
        if let Some(ji) = find_joint(l, ends[e].x, ends[e].y) {
            for c in 0..l.joints[ji].cuts.len() {
                joined.push(l.cuts[l.joints[ji].cuts[c]].street);
            }
        }
    }
    for h in 0..hosts.len() {
        joined.push(hosts[h]);
    }
    let count = (pts.len() + 1) / 2;
    for step in 0..count {
        let i = step * 2;
        let near_end = s[i] < END_REACH || length - s[i] < END_REACH;
        let p = pts[i];
        let r = if near_end { NEAR_END_GAP } else { gap };
        if near_end && any_within(ends, p, NEAR_END_GAP) {
            continue;
        }
        let rr = r + 1.0e-9;
        let found = near(l, p.x - r, p.y - r, p.x + r, p.y + r);
        for f in 0..found.len() {
            let fa = found[f].a;
            let fb = found[f].b;
            if p.x < fa.x.min(fb.x) - rr || p.x > fa.x.max(fb.x) + rr || p.y < fa.y.min(fb.y) - rr || p.y > fa.y.max(fb.y) + rr {
                continue;
            }
            let known = if near_end { contains(&joined, found[f].street) } else { contains(hosts, found[f].street) };
            if !known && point_segment(p, fa, fb) < r {
                return false;
            }
        }
    }
    true
}

// ---- growth ----

fn push_branches(l: &mut Layout, si: usize, gen: i32) {
    if gen > l.max_gen {
        return;
    }
    let from = l.streets[si].lo + 400.0 + l.rng.next() * 200.0;
    let mut s = from;
    while s < l.streets[si].hi - 400.0 {
        let p = at(&l.streets[si].path, s);
        let r = js_hypot(p.x, p.y);
        if !(r > l.reach * 0.92) {
            for k in 0..2 {
                let side = if k == 0 { 1.0 } else { -1.0 };
                let cut = if gen == 1 { 0.95 } else { 0.8 };
                if l.rng.next() > cut {
                    continue;
                }
                let pri = (gen as f64) * 10.0 + r / l.reach + l.rng.next() * 0.3;
                l.queue.push(Branch { street: si, s: s, side: side, gen: gen, pri: pri });
            }
        }
        s += l.block * (0.9 + l.rng.next() * 0.25);
    }
}

fn l_bend(a: Pt, ha: f64, b: Pt, hb: f64) -> Option<Vec<Pt>> {
    if js_cos(ha - hb).abs() >= 0.40 {
        return None;
    }
    let u_ax = js_cos(ha);
    let u_ay = js_sin(ha);
    let u_bx = js_cos(hb);
    let u_by = js_sin(hb);
    let det = u_ax * u_by - u_ay * u_bx;
    let t_a = ((b.x - a.x) * u_by - (b.y - a.y) * u_bx) / det;
    let t_b = ((b.x - a.x) * u_ay - (b.y - a.y) * u_ax) / det;
    if t_a < 480.0 || t_b < 480.0 {
        return None;
    }
    let r = (440.0f64).min(t_a * 0.72).min(t_b * 0.72);
    let p_a = along(a, ha, t_a - r);
    let p_b = along(b, hb, t_b - r);
    let n1 = (((t_a - r) / SAMPLE).ceil()).max(1.0);
    let mut out: Vec<Pt> = Vec::new();
    let c1 = n1 as usize;
    for m in 0..c1 {
        out.push(along(a, ha, (t_a - r) * (m as f64) / n1));
    }
    let arc = curve(p_a, ha, p_b, hb, 0.39);
    for k in 0..arc.len() {
        out.push(arc[k]);
    }
    let n2 = (((t_b - r) / SAMPLE).ceil()).max(1.0);
    let c2 = n2 as usize;
    for m in 1..(c2 + 1) {
        out.push(along(p_b, hb + PI, (t_b - r) * (m as f64) / n2));
    }
    Some(out)
}

// A street to join from the end `pts` (heading `h`) at distance `s` of `host`: the new path (from the start of `pts`) and
// its junction.
fn join_from(l: &mut Layout, pts: &[Pt], h: f64, host: usize, s: f64, hosts: &[usize], start: Option<Pt>) -> Option<Joined> {
    let j = junction_at(l, host, s)?;
    if let Some(st) = start {
        if js_hypot(j.x - st.x, j.y - st.y) < GROWN_MIN {
            return None;
        }
    }
    let jp = Pt { x: j.x, y: j.y };
    let mut lead: Vec<Pt> = Vec::new();
    for i in 0..pts.len() {
        lead.push(pts[i]);
    }
    let mut heading = h;
    while lead.len() > 1 && dist(lead[lead.len() - 1], jp) < 700.0 {
        lead.pop();
        let n = lead.len();
        if n > 1 {
            heading = js_atan2(lead[n - 1].y - lead[n - 2].y, lead[n - 1].x - lead[n - 2].x);
        } else {
            heading = js_atan2(pts[1].y - pts[0].y, pts[1].x - pts[0].x);
        }
    }
    let p = lead[lead.len() - 1];
    if dist(p, jp) < 300.0 || ang_diff(js_atan2(j.y - p.y, j.x - p.x), heading) > 1.75 {
        return None;
    }
    let side = (p.x - j.x) * -js_sin(j.heading) + (p.y - j.y) * js_cos(j.heading);
    let square_on = j.heading + (if side > 0.0 { 1.0 } else { -1.0 }) * PI / 2.0;
    let tilts = [0.0, 0.3, -0.3];
    for t in 0..3 {
        let arrive = square_on + tilts[t];
        if !fits_junction(l, &j, arrive) {
            continue;
        }
        let mut hs: Vec<usize> = Vec::new();
        hs.push(host);
        for q in 0..hosts.len() {
            hs.push(hosts[q]);
        }
        let ends = [lead[0], p, jp];
        let mut chosen: Option<Vec<Pt>> = None;
        for w in 0..2 {
            let cand = if w == 0 { l_bend(p, heading, jp, arrive) } else { Some(curve(p, heading, jp, arrive, 0.42)) };
            if let Some(b) = cand {
                if tightest(&b) >= 420.0 && wiggle(&b) <= 0.9 && is_clear(l, &b, l.par * 0.7, &ends, &hs) {
                    chosen = Some(b);
                    break;
                }
            }
        }
        if let Some(b) = chosen {
            let mut out: Vec<Pt> = Vec::new();
            for i in 0..(lead.len() - 1) {
                out.push(lead[i]);
            }
            for i in 0..b.len() {
                out.push(b[i]);
            }
            return Some(Joined { pts: out, j: j });
        }
    }
    None
}

// The nearest streets ahead of the end of `pts`, tried in turn.
fn join_near(l: &mut Layout, pts: &[Pt], h: f64, hosts: &[usize], start: Option<Pt>, range: f64) -> Option<Joined> {
    let p = pts[pts.len() - 1];
    let mut found: Vec<Found> = Vec::new();
    let hits = near(l, p.x - range, p.y - range, p.x + range, p.y + range);
    for i in 0..hits.len() {
        let hit = &hits[i];
        let mid = Pt { x: (hit.a.x + hit.b.x) / 2.0, y: (hit.a.y + hit.b.y) / 2.0 };
        let d = dist(p, mid);
        if !contains(hosts, hit.street) && d > 350.0 && d < range && ang_diff(js_atan2(mid.y - p.y, mid.x - p.x), h) < 1.6 {
            found.push(Found { d: d, street: hit.street, s: (hit.s0 + hit.s1) / 2.0 });
        }
    }
    // a stable sort by distance
    for i in 1..found.len() {
        let mut j = i;
        while j > 0 && found[j - 1].d - found[j].d > 0.0 {
            found.swap(j - 1, j);
            j -= 1;
        }
    }
    let mut tried: Vec<Found> = Vec::new();
    for i in 0..found.len() {
        let mut seen = false;
        for t in 0..tried.len() {
            if tried[t].street == found[i].street && (tried[t].s - found[i].s).abs() < 400.0 {
                seen = true;
            }
        }
        if seen {
            continue;
        }
        tried.push(Found { d: found[i].d, street: found[i].street, s: found[i].s });
        if let Some(hit) = join_from(l, pts, h, found[i].street, found[i].s, hosts, start) {
            return Some(hit);
        }
        if tried.len() >= 8 {
            break;
        }
    }
    None
}

fn grow(l: &mut Layout, host: usize, s: f64, side: f64, gen: i32) {
    if l.streets[host].dead {
        return;
    }
    let from = match junction_at(l, host, s) {
        Some(f) => f,
        None => return,
    };
    let h = snap90(from.heading + side * PI / 2.0);
    if !fits_junction(l, &from, h) {
        return;
    }
    let from_p = Pt { x: from.x, y: from.y };
    let mut pts: Vec<Pt> = Vec::new();
    pts.push(from_p);
    let max_length = l.limit * (if l.town {
        if gen == 1 {
            1.0
        } else {
            0.65
        }
    } else if l.hamlet {
        0.8
    } else if gen == 1 {
        0.85
    } else {
        0.6
    });
    let mut length = 0.0;
    let mut done: Option<Joined> = None;
    let hosts = [host];
    while length < max_length {
        let p = pts[pts.len() - 1];
        let ahead = along(p, h, LOOK);
        let mut hit_d = 0.0;
        let mut hit_street = 0usize;
        let mut hit_s = 0.0;
        let mut have_hit = false;
        let found = near(l, p.x, p.y, ahead.x, ahead.y);
        for f in 0..found.len() {
            let hit = &found[f];
            if let Some(x) = segments_cross(p, ahead, hit.a, hit.b) {
                if dist(x, from_p) < 120.0 {
                    continue;
                }
                let d = dist(p, x);
                if !have_hit || d < hit_d {
                    let mut den = dist(hit.a, hit.b);
                    if den == 0.0 {
                        den = 1.0;
                    }
                    have_hit = true;
                    hit_d = d;
                    hit_street = hit.street;
                    hit_s = hit.s0 + (hit.s1 - hit.s0) * dist(hit.a, x) / den;
                }
            }
        }
        if have_hit && length + hit_d >= GROWN_MIN && pts.len() > 1 {
            done = join_from(l, &pts, h, hit_street, hit_s, &hosts, Some(from_p));
        }
        if done.is_some() || (have_hit && hit_d < 450.0) {
            break;
        }
        let q = along(p, h, STEP);
        if js_hypot(q.x, q.y) > l.reach {
            break;
        }
        // a street alongside is kept a block's depth off, any other a lot's width
        let par = l.par;
        let parr = par + 1.0e-9;
        let near_q = near(l, q.x - par, q.y - par, q.x + par, q.y + par);
        let mut crowded = false;
        for f in 0..near_q.len() {
            let hit = &near_q[f];
            if hit.street == host && length < END_REACH {
                continue;
            }
            if q.x < hit.a.x.min(hit.b.x) - parr || q.x > hit.a.x.max(hit.b.x) + parr || q.y < hit.a.y.min(hit.b.y) - parr || q.y > hit.a.y.max(hit.b.y) + parr {
                continue;
            }
            let d = point_segment(q, hit.a, hit.b);
            if d < 350.0 && length >= 350.0 {
                crowded = true;
                break;
            }
            let hs = js_atan2(hit.b.y - hit.a.y, hit.b.x - hit.a.x);
            if d < par && length >= END_REACH / 2.0 && ang_diff(hs, h).min(ang_diff(hs + PI, h)) < 0.7 {
                crowded = true;
                break;
            }
        }
        if !crowded {
            let n = pts.len() as i64;
            for i in 0..pts.len() {
                if (i as i64) < n - 4 && dist(pts[i], q) < 600.0 {
                    crowded = true;
                    break;
                }
            }
        }
        if crowded {
            break;
        }
        pts.push(q);
        length += STEP;
    }
    if done.is_none() && pts.len() > 1 {
        done = join_near(l, &pts, h, &hosts, Some(from_p), 1600.0);
    }
    if done.is_none() && length < GROWN_MIN {
        return;
    }
    let street = match done {
        Some(d) => {
            let st = add_street(l, d.pts, SIDE, -1, -1);
            join(l, &from);
            add_cut(l, st, 0.0, from.x, from.y);
            join(l, &d.j);
            let len = l.streets[st].path.length;
            add_cut(l, st, len, d.j.x, d.j.y);
            st
        }
        None => {
            let st = add_street(l, pts, SIDE, -1, -1);
            join(l, &from);
            add_cut(l, st, 0.0, from.x, from.y);
            st
        }
    };
    push_branches(l, street, gen + 1);
}

// ---- finishing: loose ends, corners and anything cut off ----

fn end_s(l: &Layout, si: usize, end: i32) -> f64 {
    if end == 0 {
        l.streets[si].lo
    } else {
        l.streets[si].hi
    }
}

fn gate_at(l: &Layout, si: usize, end: i32) -> bool {
    let st = &l.streets[si];
    if st.ends[end as usize] < 0 {
        return false;
    }
    if end == 0 {
        st.lo <= 1.0
    } else {
        st.hi >= st.path.length - 1.0
    }
}

// A street's end is loose when no other street leaves from it.
fn is_loose(l: &Layout, si: usize, end: i32) -> bool {
    if gate_at(l, si, end) {
        return false;
    }
    let es = end_s(l, si, end);
    let st = &l.streets[si];
    for i in 0..st.cuts.len() {
        let c = &l.cuts[st.cuts[i]];
        if (c.s - es).abs() < 1.0 {
            let arms = arms_at(l, c.x, c.y);
            return all_arms_on(&arms, si);
        }
    }
    true
}

// The junction (a cut) nearest the end `end` of a street, if it has one.
fn last_junction(l: &Layout, si: usize, end: i32) -> Option<usize> {
    let es = end_s(l, si, end);
    let st = &l.streets[si];
    let mut best: i64 = -1;
    for i in 0..st.cuts.len() {
        let ci = st.cuts[i];
        let c = &l.cuts[ci];
        if c.s < st.lo - 1.0 || c.s > st.hi + 1.0 || (c.s - es).abs() < 1.0 {
            continue;
        }
        if all_arms_on(&arms_at(l, c.x, c.y), si) {
            continue;
        }
        if best < 0 {
            best = ci as i64;
        } else if end == 1 {
            if c.s > l.cuts[best as usize].s {
                best = ci as i64;
            }
        } else if c.s < l.cuts[best as usize].s {
            best = ci as i64;
        }
    }
    if best < 0 {
        None
    } else {
        Some(best as usize)
    }
}

// Cut a street back from `end` to its last junction; one with none left goes altogether.
fn trim(l: &mut Layout, si: usize, end: i32) {
    let c = match last_junction(l, si, end) {
        Some(c) => c,
        None => {
            drop_street(l, si);
            return;
        }
    };
    let cs = l.cuts[c].s;
    let lo = if end == 0 { cs } else { l.streets[si].lo };
    let hi = if end == 1 { cs } else { l.streets[si].hi };
    if hi - lo < 60.0 {
        drop_street(l, si);
        return;
    }
    l.streets[si].lo = lo;
    l.streets[si].hi = hi;
    let cuts = l.streets[si].cuts.clone();
    for i in 0..cuts.len() {
        let s = l.cuts[cuts[i]].s;
        if s < lo - 1.0 || s > hi + 1.0 {
            remove_cut(l, si, cuts[i]);
        }
    }
}

fn end_point(l: &Layout, si: usize, end: i32) -> Pt {
    let p = at(&l.streets[si].path, end_s(l, si, end));
    Pt { x: js_round(p.x), y: js_round(p.y) }
}

fn has_court(l: &Layout, p: Pt) -> bool {
    for i in 0..l.courts.len() {
        if l.courts[i].x == p.x && l.courts[i].y == p.y {
            return true;
        }
    }
    false
}

// The street turned so the loose end is at `hi`, with its path cut off there.
fn to_tail(l: &mut Layout, si: usize, end: i32) {
    if end == 0 {
        reverse(l, si);
    }
    if l.streets[si].hi < l.streets[si].path.length - 1.0 {
        let hi = l.streets[si].hi;
        let pts = slice(l, si, 0.0, hi);
        repath(l, si, pts);
    }
    l.streets[si].hi = l.streets[si].path.length;
    let hi = l.streets[si].hi;
    let mut stale: i64 = -1;
    for i in 0..l.streets[si].cuts.len() {
        let ci = l.streets[si].cuts[i];
        if (l.cuts[ci].s - hi).abs() < 1.0 {
            stale = ci as i64;
            break;
        }
    }
    if stale >= 0 {
        remove_cut(l, si, stale as usize);
    }
}

fn extend(l: &mut Layout, si: usize, end: i32) -> bool {
    to_tail(l, si, end);
    let h = at(&l.streets[si].path, l.streets[si].path.length).a;
    // from the end first, then from a little way back, where there may be more room to turn
    let backs = [0.0, 450.0, 900.0];
    for b in 0..3 {
        let back = backs[b];
        let len = l.streets[si].path.length;
        let base: Vec<Pt> = if back != 0.0 { slice(l, si, 0.0, len - back) } else { l.streets[si].path.pts.clone() };
        let mut last_cut = 0.0;
        for i in 0..l.streets[si].cuts.len() {
            let s = l.cuts[l.streets[si].cuts[i]].s;
            if s > last_cut {
                last_cut = s;
            }
        }
        if back != 0.0 && len - back < last_cut + 100.0 {
            break;
        }
        let from_a = if back != 0.0 { at(&l.streets[si].path, len - back).a } else { h };
        let full = l.streets[si].hi;
        l.streets[si].hi = len - back - 200.0; // the street itself is no target near the end being extended
        let seed = [base[base.len() - 1]];
        let none: [usize; 0] = [];
        let hit = join_near(l, &seed, from_a, &none, None, 2200.0);
        l.streets[si].hi = full;
        if let Some(hit) = hit {
            let mut pts: Vec<Pt> = Vec::new();
            for i in 0..(base.len() - 1) {
                pts.push(base[i]);
            }
            for i in 0..hit.pts.len() {
                pts.push(hit.pts[i]);
            }
            repath(l, si, pts);
            l.streets[si].hi = l.streets[si].path.length;
            join(l, &hit.j);
            let n = l.streets[si].path.length;
            add_cut(l, si, n, hit.j.x, hit.j.y);
            return true;
        }
    }
    false
}

struct Pair {
    i: usize,
    k: usize,
    d: f64,
}

fn out_heading(l: &Layout, e: (usize, i32)) -> f64 {
    let (si, end) = e;
    let es = end_s(l, si, end);
    at(&l.streets[si].path, es + (if end == 0 { 1.0 } else { -1.0 })).a + (if end == 0 { PI } else { 0.0 })
}

fn pair_up(l: &mut Layout, ends: &[(usize, i32)]) -> bool {
    let mut changed = false;
    let mut used: Vec<usize> = Vec::new();
    let mut pairs: Vec<Pair> = Vec::new();
    for i in 0..ends.len() {
        for k in (i + 1)..ends.len() {
            let d = dist(end_point(l, ends[i].0, ends[i].1), end_point(l, ends[k].0, ends[k].1));
            if d >= 500.0 && d <= 3200.0 {
                pairs.push(Pair { i: i, k: k, d: d });
            }
        }
    }
    for i in 1..pairs.len() {
        let mut j = i;
        while j > 0 && pairs[j - 1].d - pairs[j].d > 0.0 {
            pairs.swap(j - 1, j);
            j -= 1;
        }
    }
    for pi in 0..pairs.len() {
        let i = pairs[pi].i;
        let k = pairs[pi].k;
        if contains(&used, i) || contains(&used, k) || ends[i].0 == ends[k].0 || l.streets[ends[i].0].dead || l.streets[ends[k].0].dead {
            continue;
        }
        let a = end_point(l, ends[i].0, ends[i].1);
        let b = end_point(l, ends[k].0, ends[k].1);
        let ha = out_heading(l, ends[i]);
        let hb = out_heading(l, ends[k]);
        if ang_diff(ha, js_atan2(b.y - a.y, b.x - a.x)) > 1.9 || ang_diff(hb, js_atan2(a.y - b.y, a.x - b.x)) > 1.9 {
            continue;
        }
        let reach_k = (0.75f64).min(0.3 + dist(a, b) / 6000.0);
        let hosts = [ends[i].0, ends[k].0];
        let pe = [a, b];
        let mut chosen: Option<Vec<Pt>> = None;
        for w in 0..2 {
            let cand = if w == 0 { l_bend(a, ha, b, hb) } else { Some(curve(a, ha, b, hb, reach_k)) };
            if let Some(bd) = cand {
                if tightest(&bd) < 360.0 || wiggle(&bd) > 0.9 {
                    continue;
                }
                let mut outside = false;
                for q in 0..bd.len() {
                    if js_hypot(bd[q].x, bd[q].y) > l.reach * 1.05 {
                        outside = true;
                        break;
                    }
                }
                if outside {
                    continue;
                }
                if is_clear(l, &bd, l.par * 0.75, &pe, &hosts) {
                    chosen = Some(bd);
                    break;
                }
            }
        }
        let bend = match chosen {
            Some(bd) => bd,
            None => continue,
        };
        for w in 0..2 {
            let (si, end) = if w == 0 { ends[i] } else { ends[k] };
            let p = if w == 0 { a } else { b };
            let es = end_s(l, si, end);
            let mut old: i64 = -1;
            for c in 0..l.streets[si].cuts.len() {
                let ci = l.streets[si].cuts[c];
                if (l.cuts[ci].s - es).abs() < 1.0 {
                    old = ci as i64;
                    break;
                }
            }
            if old >= 0 {
                remove_cut(l, si, old as usize);
            }
            add_cut(l, si, es, p.x, p.y);
        }
        let lane = add_street(l, bend, SIDE, -1, -1);
        add_cut(l, lane, 0.0, a.x, a.y);
        let len = l.streets[lane].path.length;
        add_cut(l, lane, len, b.x, b.y);
        used.push(i);
        used.push(k);
        changed = true;
    }
    changed
}

fn loose_ends(l: &Layout) -> Vec<(usize, i32)> {
    let mut out: Vec<(usize, i32)> = Vec::new();
    for si in 0..l.streets.len() {
        for end in 0..2 {
            if !l.streets[si].dead && is_loose(l, si, end) && !has_court(l, end_point(l, si, end)) {
                out.push((si, end));
            }
        }
    }
    out
}

fn finish_ends(l: &mut Layout, connect: bool, no_courts: &[Pt]) -> bool {
    let mut changed = false;
    if connect {
        let ends = loose_ends(l);
        for e in 0..ends.len() {
            let (si, end) = ends[e];
            if !l.streets[si].dead && is_loose(l, si, end) && extend(l, si, end) {
                changed = true;
            }
        }
        let ends2 = loose_ends(l);
        if pair_up(l, &ends2) {
            changed = true;
        }
    }
    let ends = loose_ends(l);
    for e in 0..ends.len() {
        let (si, end) = ends[e];
        if l.streets[si].dead || !is_loose(l, si, end) {
            continue;
        }
        let c = last_junction(l, si, end);
        let tail = match c {
            Some(ci) => (end_s(l, si, end) - l.cuts[ci].s).abs(),
            None => 0.0,
        };
        let p = end_point(l, si, end);
        changed = true;
        let cs = match c {
            Some(ci) => l.cuts[ci].s,
            None => 0.0,
        };
        if c.is_some() && tail >= COURT_MIN && l.streets[si].cls != MAIN && js_hypot(p.x, p.y) <= l.limit {
            if tail > COURT_MAX {
                if end == 1 {
                    l.streets[si].hi = cs + COURT_MAX;
                } else {
                    l.streets[si].lo = cs - COURT_MAX;
                }
            }
            let far_pt = end_point(l, si, end);
            let mut banned = false;
            for n in 0..no_courts.len() {
                if no_courts[n].x == far_pt.x && no_courts[n].y == far_pt.y {
                    banned = true;
                }
            }
            if (l.town && js_hypot(far_pt.x, far_pt.y) < 2800.0) || banned {
                trim(l, si, end);
            } else if !has_court(l, far_pt) {
                l.courts.push(far_pt);
            }
        } else {
            trim(l, si, end);
        }
    }
    changed
}

fn room(l: &Layout, arm: &Arm) -> f64 {
    let st = &l.streets[arm.street];
    let cs = l.cuts[arm.cut].s;
    let mut m = if arm.dir > 0.0 { st.hi - cs } else { cs - st.lo };
    for i in 0..st.cuts.len() {
        let d = (l.cuts[st.cuts[i]].s - cs) * arm.dir;
        if d > 1.0 && d < m {
            m = d;
        }
    }
    m
}

fn is_loose_beyond(l: &Layout, arm: &Arm, len: f64) -> bool {
    let st = &l.streets[arm.street];
    let cs = l.cuts[arm.cut].s;
    for i in 0..st.cuts.len() {
        if ((l.cuts[st.cuts[i]].s - cs) * arm.dir - len).abs() < 1.0 {
            return false;
        }
    }
    true
}

fn gated(l: &Layout, arm: &Arm) -> bool {
    let e = l.streets[arm.street].ends;
    (e[0] >= 0 && l.gates[e[0] as usize].real) || (e[1] >= 0 && l.gates[e[1] as usize].real)
}

// Two arms meeting at an angle are a corner: both streets are cut back from it and joined by a curve. Where there is no
// room, one goes.
fn round_corners(l: &mut Layout) -> bool {
    let mut changed = false;
    let mut keys: Vec<Pt> = Vec::new();
    for i in 0..l.joints.len() {
        keys.push(Pt { x: l.joints[i].x, y: l.joints[i].y });
    }
    for kk in 0..keys.len() {
        let ji = match find_joint(l, keys[kk].x, keys[kk].y) {
            Some(ji) => ji,
            None => continue,
        };
        let first = l.joints[ji].cuts[0];
        let arms = arms_at(l, l.cuts[first].x, l.cuts[first].y);
        if arms.len() != 2 || arms[0].street == arms[1].street || ang_diff(arms[0].a, arms[1].a) >= STRAIGHT {
            continue;
        }
        changed = true;
        let lengths = [room(l, &arms[0]), room(l, &arms[1])];
        let mut r = CORNER;
        for i in 0..2 {
            let v = lengths[i] - (if is_loose_beyond(l, &arms[i], lengths[i]) { 0.0 } else { 20.0 });
            if v < r {
                r = v;
            }
        }
        let mut bend: Vec<Pt> = Vec::new();
        let mut have_bend = false;
        let mut pp = PtA { x: 0.0, y: 0.0, a: 0.0 };
        let mut qq = PtA { x: 0.0, y: 0.0, a: 0.0 };
        if r >= CORNER_MIN {
            let sa = l.cuts[arms[0].cut].s + arms[0].dir * r;
            let sb = l.cuts[arms[1].cut].s + arms[1].dir * r;
            let p0 = at(&l.streets[arms[0].street].path, sa);
            let q0 = at(&l.streets[arms[1].street].path, sb);
            let pa = at(&l.streets[arms[0].street].path, sa - arms[0].dir).a + (if arms[0].dir > 0.0 { PI } else { 0.0 });
            let qa = at(&l.streets[arms[1].street].path, sb - arms[1].dir).a + (if arms[1].dir > 0.0 { PI } else { 0.0 });
            pp = PtA { x: js_round(p0.x), y: js_round(p0.y), a: pa };
            qq = PtA { x: js_round(q0.x), y: js_round(q0.y), a: qa };
            let pts = curve(Pt { x: pp.x, y: pp.y }, pp.a, Pt { x: qq.x, y: qq.y }, qq.a, 0.4);
            let pe = [Pt { x: pp.x, y: pp.y }, Pt { x: qq.x, y: qq.y }];
            let none: [usize; 0] = [];
            if tightest(&pts) >= 200.0 && is_clear(l, &pts, 0.0, &pe, &none) {
                bend = pts;
                have_bend = true;
            }
        }
        if !have_bend {
            // no room to round it: the shorter arm goes, never one that carries a road from outside
            let lose = if gated(l, &arms[0]) {
                1
            } else if gated(l, &arms[1]) {
                0
            } else if lengths[0] < lengths[1] {
                0
            } else {
                1
            };
            let ls = arms[lose].street;
            let lc = arms[lose].cut;
            let ldir = arms[lose].dir;
            remove_cut(l, ls, lc);
            let lcs = l.cuts[lc].s;
            let mut edge = if ldir > 0.0 { f64::INFINITY } else { f64::NEG_INFINITY };
            for i in 0..l.streets[ls].cuts.len() {
                let s = l.cuts[l.streets[ls].cuts[i]].s;
                if ldir > 0.0 {
                    if s > lcs && s < edge {
                        edge = s;
                    }
                } else if s < lcs && s > edge {
                    edge = s;
                }
            }
            if !edge.is_finite() {
                drop_street(l, ls);
            } else if ldir > 0.0 {
                l.streets[ls].lo = edge;
            } else {
                l.streets[ls].hi = edge;
            }
            continue;
        }
        for w in 0..2 {
            let arm = &arms[w];
            let p = if w == 0 { pp } else { qq };
            let s = l.cuts[arm.cut].s + arm.dir * r;
            remove_cut(l, arm.street, arm.cut);
            if arm.dir > 0.0 {
                l.streets[arm.street].lo = s;
            } else {
                l.streets[arm.street].hi = s;
            }
            let mut there: i64 = -1;
            for i in 0..l.streets[arm.street].cuts.len() {
                let ci = l.streets[arm.street].cuts[i];
                if (l.cuts[ci].s - s).abs() < 1.0 {
                    there = ci as i64;
                    break;
                }
            }
            if there >= 0 {
                remove_cut(l, arm.street, there as usize);
            }
            add_cut(l, arm.street, s, p.x, p.y);
        }
        let ca = l.streets[arms[0].street].cls;
        let cb = l.streets[arms[1].street].cls;
        let lane = add_street(l, bend, if ca == cb { ca } else { SIDE }, -1, -1);
        add_cut(l, lane, 0.0, pp.x, pp.y);
        let len = l.streets[lane].path.length;
        add_cut(l, lane, len, qq.x, qq.y);
    }
    changed
}

// Whatever no longer reaches the through street goes.
fn drop_cut_off(l: &mut Layout, through: usize) -> bool {
    let mut seen: Vec<usize> = Vec::new();
    seen.push(through);
    let mut todo: Vec<usize> = Vec::new();
    todo.push(through);
    while todo.len() > 0 {
        let street = todo.pop().unwrap();
        for i in 0..l.streets[street].cuts.len() {
            let c = &l.cuts[l.streets[street].cuts[i]];
            if let Some(ji) = find_joint(l, c.x, c.y) {
                for e in 0..l.joints[ji].cuts.len() {
                    let other = l.cuts[l.joints[ji].cuts[e]].street;
                    if !l.streets[other].dead && !contains(&seen, other) {
                        seen.push(other);
                        todo.push(other);
                    }
                }
            }
        }
    }
    let mut changed = false;
    for si in 0..l.streets.len() {
        if !l.streets[si].dead && !contains(&seen, si) {
            drop_street(l, si);
            changed = true;
        }
    }
    changed
}

// Streets that carry straight on through a point become one, so a frontage runs on where nothing leaves it.
fn merge_straight(l: &mut Layout) {
    let mut keys: Vec<Pt> = Vec::new();
    for i in 0..l.joints.len() {
        keys.push(Pt { x: l.joints[i].x, y: l.joints[i].y });
    }
    for kk in 0..keys.len() {
        let ji = match find_joint(l, keys[kk].x, keys[kk].y) {
            Some(ji) => ji,
            None => continue,
        };
        let first = l.joints[ji].cuts[0];
        let arms = arms_at(l, l.cuts[first].x, l.cuts[first].y);
        if arms.len() != 2 || arms[0].street == arms[1].street || l.streets[arms[0].street].cls != l.streets[arms[1].street].cls {
            continue;
        }
        let a = arms[0].street;
        let b = arms[1].street;
        if arms[0].dir > 0.0 {
            reverse(l, a);
        }
        if arms[1].dir < 0.0 {
            reverse(l, b);
        }
        remove_cut(l, a, arms[0].cut);
        remove_cut(l, b, arms[1].cut);
        let a_lo = l.streets[a].lo;
        let a_hi = l.streets[a].hi;
        let b_lo = l.streets[b].lo;
        let b_hi = l.streets[b].hi;
        let head = slice(l, a, a_lo, a_hi);
        let rest = slice(l, b, b_lo, b_hi);
        let offset = path_s(&head)[head.len() - 1] - b_lo;
        for i in 0..l.streets[a].cuts.len() {
            let ci = l.streets[a].cuts[i];
            l.cuts[ci].s -= a_lo;
        }
        let mut moved: Vec<Cut> = Vec::new();
        for i in 0..l.streets[b].cuts.len() {
            let c = &l.cuts[l.streets[b].cuts[i]];
            moved.push(Cut { street: a, s: c.s + offset, x: c.x, y: c.y });
        }
        drop_street(l, b);
        let end0 = l.streets[a].ends[0];
        let end1 = l.streets[b].ends[1];
        l.streets[a].ends = [end0, end1];
        let mut pts: Vec<Pt> = Vec::new();
        for i in 0..head.len() {
            pts.push(head[i]);
        }
        for i in 1..rest.len() {
            pts.push(rest[i]);
        }
        repath(l, a, pts);
        l.streets[a].lo = 0.0;
        l.streets[a].hi = l.streets[a].path.length;
        for i in 0..moved.len() {
            add_cut(l, a, moved[i].s, moved[i].x, moved[i].y);
        }
    }
}

// ---- segments ----

fn marks_set(marks: &mut Vec<Mark>, s: f64, x: f64, y: f64) {
    for i in 0..marks.len() {
        if marks[i].s == s {
            marks[i].x = x;
            marks[i].y = y;
            return;
        }
    }
    marks.push(Mark { s: s, x: x, y: y });
}

fn marks_get(marks: &[Mark], s: f64) -> Pt {
    for i in 0..marks.len() {
        if marks[i].s == s {
            return Pt { x: marks[i].x, y: marks[i].y };
        }
    }
    Pt { x: 0.0, y: 0.0 }
}

// mark(s): a stop at s unless one is within 150 of it already.
fn mark_near(marks: &mut Vec<Mark>, path: &Path, s: f64) {
    for i in 0..marks.len() {
        if (marks[i].s - s).abs() < 150.0 {
            return;
        }
    }
    let v = at(path, s);
    marks_set(marks, s, js_round(v.x), js_round(v.y));
}

fn make_segments(l: &mut Layout, urban: f64) {
    for si in 0..l.streets.len() {
        let lo = l.streets[si].lo;
        let hi = l.streets[si].hi;
        if l.streets[si].dead || hi - lo < 60.0 {
            continue;
        }
        let w = road_width(l.streets[si].cls);
        let plen = l.streets[si].path.length;
        let mut marks: Vec<Mark> = Vec::new();
        for i in 0..l.streets[si].cuts.len() {
            let c = &l.cuts[l.streets[si].cuts[i]];
            if c.s >= lo - 1.0 && c.s <= hi + 1.0 {
                marks_set(&mut marks, c.s, c.x, c.y);
            }
        }
        // where a road from outside reaches the built-up part, it narrows from its own width to the street's
        let mut outer: Vec<Outer> = Vec::new();
        for end in 0..2 {
            let gi = l.streets[si].ends[end];
            if gi < 0 || !l.gates[gi as usize].real {
                continue;
            }
            let gate = l.gates[gi as usize];
            let edge = if end == 0 { 0.0 } else { plen };
            let step = if end == 0 { 40.0 } else { -40.0 };
            let mut s = edge;
            while s >= 0.0 && s <= plen {
                let p = at(&l.streets[si].path, s);
                if js_hypot(p.x, p.y) <= urban {
                    break;
                }
                s += step;
            }
            s = s.min(plen).max(0.0);
            marks_set(&mut marks, edge, gate.x, gate.y);
            let gw = road_width(gate.cls);
            let dir = if end == 0 { 1.0 } else { -1.0 };
            let total = (s - edge).abs();
            if total < 150.0 {
                continue;
            }
            let mut steps_w: Vec<f64> = Vec::new();
            steps_w.push(gw);
            if gw > w && total > TAPER * 3.0 {
                steps_w.push(gw - (gw - w) / 3.0);
                steps_w.push(gw - (gw - w) * 2.0 / 3.0);
            }
            let mut from = edge;
            let n = steps_w.len();
            for i in 0..n {
                let to = if i == n - 1 { s } else { s - dir * TAPER * ((n - 1 - i) as f64) };
                mark_near(&mut marks, &l.streets[si].path, to);
                outer.push(Outer { from: from.min(to), to: from.max(to), w: js_round(steps_w[i]), cls: gate.cls });
                from = to;
            }
        }
        mark_near(&mut marks, &l.streets[si].path, lo);
        mark_near(&mut marks, &l.streets[si].path, hi);
        let mut stops: Vec<f64> = Vec::new();
        for i in 0..marks.len() {
            stops.push(marks[i].s);
        }
        for i in 1..stops.len() {
            let mut j = i;
            while j > 0 && stops[j - 1] - stops[j] > 0.0 {
                stops.swap(j - 1, j);
                j -= 1;
            }
        }
        let mut run: Vec<Run> = Vec::new();
        let cls_street = l.streets[si].cls;
        for ii in 0..(stops.len() - 1) {
            let path = &l.streets[si].path;
            let s0 = stops[ii];
            let s1 = stops[ii + 1];
            let len = s1 - s0;
            // cut into pieces by length or by bend, whichever runs out first: a curve that turns mostly at one end gets
            // short pieces there
            let steps = ((len / 20.0).ceil()).max(1.0);
            let nsteps = steps as usize;
            let mut load: Vec<f64> = Vec::new();
            load.push(0.0);
            let mut prev = at(path, s0 + 1.0).a;
            for i in 1..(nsteps + 1) {
                let a = at(path, (s0 + len * (i as f64) / steps).min(s1 - 1.0)).a;
                let add = (len / steps / PIECE).max(ang_diff(a, prev) / PIECE_TURN);
                let last = load[i - 1];
                load.push(last + add);
                prev = a;
            }
            let mut n = ((load[nsteps] - 1e-6).ceil()).max(1.0);
            while n > 1.0 && len / n < 80.0 {
                n -= 1.0;
            }
            let mut pts: Vec<Pt> = Vec::new();
            pts.push(marks_get(&marks, s0));
            let mut i2 = 1;
            let mut k = 1.0;
            while k < n {
                let target = load[nsteps] * k / n;
                while i2 < load.len() && load[i2] < target {
                    i2 += 1;
                }
                let frac = (i2 as f64) - 1.0 + (target - load[i2 - 1]) / (load[i2] - load[i2 - 1]);
                let p = at(path, s0 + len * frac / steps);
                pts.push(Pt { x: js_round(p.x), y: js_round(p.y) });
                k += 1.0;
            }
            pts.push(marks_get(&marks, s1));
            let mid = (s0 + s1) / 2.0;
            let mut outside: i64 = -1;
            for o in 0..outer.len() {
                if mid >= outer[o].from && mid <= outer[o].to {
                    outside = o as i64;
                    break;
                }
            }
            let cls = if outside >= 0 { outer[outside as usize].cls } else { cls_street };
            let width = if outside >= 0 { outer[outside as usize].w } else { w };
            for kx in 1..pts.len() {
                let a = pts[kx - 1];
                let b = pts[kx];
                if a.x == b.x && a.y == b.y {
                    continue;
                }
                let seg = Seg { x1: a.x, y1: a.y, x2: b.x, y2: b.y, w: width, cls: cls };
                if outside >= 0 {
                    l.approaches.push(seg);
                } else {
                    l.segments.push(seg);
                }
            }
            if outside < 0 {
                run.push(Run { pts: pts, w: width, cls: cls, from: s0, to: s1 });
            }
        }
        // Frontages: one side of the street between the side roads that leave on that side, so a T junction leaves the
        // far side whole.
        for sd in 0..2 {
            let side: i32 = if sd == 0 { -1 } else { 1 };
            let mut open: Vec<Pt> = Vec::new();
            let mut open_w = 0.0;
            let mut open_cls = 0;
            let mut is_open = false;
            for i in 0..run.len() {
                if !is_open {
                    open = Vec::new();
                    for q in 0..run[i].pts.len() {
                        open.push(run[i].pts[q]);
                    }
                    open_w = run[i].w;
                    open_cls = run[i].cls;
                    is_open = true;
                } else {
                    for q in 1..run[i].pts.len() {
                        open.push(run[i].pts[q]);
                    }
                }
                if i + 1 < run.len() && run[i + 1].from == run[i].to && !branches(l, si, &marks, run[i].to, side) {
                    continue;
                }
                let first = open[0];
                let last = open[open.len() - 1];
                let mut pts: Vec<Pt> = Vec::new();
                for q in 0..open.len() {
                    pts.push(open[q]);
                }
                l.frontages.push(Frontage { x1: first.x, y1: first.y, x2: last.x, y2: last.y, w: open_w, cls: open_cls, side: side, pts: pts });
                is_open = false;
            }
        }
    }
}

// Does a side road leave street `si` at its stop `s` on the given side (not straight on, nor straight back)?
fn branches(l: &Layout, si: usize, marks: &[Mark], s: f64, side: i32) -> bool {
    let p = marks_get(marks, s);
    let a = at(&l.streets[si].path, s).a;
    let arms = arms_at(l, p.x, p.y);
    for i in 0..arms.len() {
        let h = arms[i].a;
        if ang_diff(h, a) > 0.35 && ang_diff(h, a + PI) > 0.35 {
            let sn = js_sin(h - a);
            let sign = if sn > 0.0 {
                1
            } else if sn < 0.0 {
                -1
            } else {
                0
            };
            if sign == side {
                return true;
            }
        }
    }
    false
}

// ---- the layout ----

// The street layout of a town. `rng` is the town's generator (it is advanced as the JS one is, for the caller's own
// later draws); `gates` the roads from outside; `limit`, `urban` as above (the game: urban = limit * 0.92);
// `spokes` how many side roads a town with no road from outside gets (the game: 4); `open_ends` keeps their far ends
// (an island's run on toward the shore); `no_courts` the far ends ("x,y" of the JS) of dead ends that are never kept
// as courts.
pub fn layout_town_streets(rng: &mut Mulberry, gates: &[Gate], limit: f64, urban: f64, spokes: i32, open_ends: bool, no_courts: &[Pt]) -> Layout {
    let mut g = Growing::new(*rng, gates, limit, urban, spokes, open_ends, no_courts);
    while !g.step() {}
    *rng = g.l.rng;
    g.layout()
}

// A layout that is being made, for a caller that has not the time for all of it at once: the same steps give the same streets.
pub struct Growing {
    l: Layout,
    stage: i32,
    through: usize,
    rest: Vec<usize>, // the gates to join yet
    joined: usize,
    guard: i32,
    pass: i32,
    urban: f64,
    no_courts: Vec<Pt>,
}

const JOIN: i32 = 0;
const GROW: i32 = 1;
const FINISH: i32 = 2;
const SEGMENTS: i32 = 3;
const DONE: i32 = 4;
const BRANCHES: i32 = 6; // a step grows

impl Growing {
    // The gates, and the street through the town.
    pub fn new(rng: Mulberry, gates: &[Gate], limit: f64, urban: f64, spokes: i32, open_ends: bool, no_courts: &[Pt]) -> Growing {
        let mut l = empty_layout(rng, limit, open_ends);
        let mut rest: Vec<usize> = Vec::new();
        let through = begin(&mut l, gates, spokes, &mut rest);
        let mut kept: Vec<Pt> = Vec::new();
        for i in 0..no_courts.len() {
            kept.push(no_courts[i]);
        }
        Growing { l: l, stage: if through.is_some() { JOIN } else { DONE }, through: through.unwrap_or(0), rest: rest, joined: 0, guard: 0, pass: 0, urban: urban, no_courts: kept }
    }

    // Goes on with it for what `cost` said; true when it is done.
    pub fn step(&mut self) -> bool {
        let l = &mut self.l;
        if self.stage == JOIN {
            // ---- 3. every other road joins the network, arriving square to the street it meets ----
            if self.joined < self.rest.len() {
                join_gate(l, self.rest[self.joined]);
                self.joined += 1;
            } else {
                let n0 = l.streets.len();
                for si in 0..n0 {
                    push_branches(l, si, 1);
                }
                self.stage = GROW;
            }
        } else if self.stage == GROW {
            // ---- 4. growth: side streets branch off every street a block apart, then off each other ----
            let mut n = 0;
            while l.queue.len() > 0 && self.guard < 600 && n < BRANCHES {
                let mut first = 0;
                for i in 1..l.queue.len() {
                    if l.queue[i].pri < l.queue[first].pri {
                        first = i;
                    }
                }
                let b = l.queue.remove(first);
                grow(l, b.street, b.s, b.side, b.gen);
                self.guard += 1;
                n += 1;
            }
            if l.queue.len() == 0 || self.guard >= 600 {
                self.stage = FINISH;
            }
        } else if self.stage == FINISH {
            // ---- 5. finishing: loose ends, corners and anything cut off, at most 12 times over ----
            let mut changed = drop_cut_off(l, self.through);
            if round_corners(l) {
                changed = true;
            }
            if finish_ends(l, self.pass < 3, &self.no_courts) {
                changed = true;
            }
            self.pass += 1;
            if !changed || self.pass >= 12 {
                self.stage = SEGMENTS;
            }
        } else if self.stage == SEGMENTS {
            merge_straight(l);
            // ---- 7. segments ----
            make_segments(l, self.urban);
            self.stage = DONE;
        }
        self.stage == DONE
    }

    // What the next step costs, about, in microseconds (a road's joining: 1 to 3 ms in a village or town, less in a hamlet).
    pub fn cost(&self) -> i32 {
        let n = self.l.streets.len() as i32;
        if self.stage == JOIN && self.joined < self.rest.len() {
            2000
        } else if self.stage == FINISH {
            40 + n * 5
        } else if self.stage == SEGMENTS {
            100 + n * 15 // (with what a plan makes of them, Job::pave)
        } else {
            50
        }
    }

    pub fn rng(&self) -> Mulberry {
        self.l.rng
    }

    // The streets, once `step` has said that they are done.
    pub fn layout(self) -> Layout {
        let mut l = self.l;
        l.cells = Vec::new();
        l.pieces = Vec::new();
        l.joints = Vec::new();
        l.queue = Vec::new();
        l
    }
}

fn empty_layout(rng: Mulberry, limit: f64, open_ends: bool) -> Layout {
    let town = limit > 3500.0;
    let hamlet = limit < 2000.0;
    let mut cells: Vec<Vec<usize>> = Vec::new();
    for _ in 0..(GRID_N * GRID_N) {
        cells.push(Vec::new());
    }
    Layout {
        segments: Vec::new(),
        approaches: Vec::new(),
        frontages: Vec::new(),
        courts: Vec::new(),
        gates: Vec::new(),
        streets: Vec::new(),
        cuts: Vec::new(),
        joints: Vec::new(),
        cells: cells,
        pieces: Vec::new(),
        stamp: 0,
        queue: Vec::new(),
        rng: rng,
        limit: limit,
        open_ends: open_ends,
        town: town,
        hamlet: hamlet,
        reach: limit,
        block: if town { 1320.0 } else { 1300.0 }, // spacing of side streets along a street (a lot's depth each side and the street)
        par: if town { 1050.0 } else { 1060.0 }, // nearest a street may run alongside another
        max_gen: if hamlet { 1 } else { 3 },
    }
}

fn fill_gate(l: &mut Layout, a: f64) {
    let rr = if l.open_ends { l.limit * 0.95 } else { l.limit * 0.75 };
    let x = js_round(js_cos(a) * rr);
    let y = js_round(js_sin(a) * rr);
    let inward = a + PI;
    l.gates.push(Gate { x: x, y: y, dx: js_cos(inward), dy: js_sin(inward), cls: SIDE, a: a, real: false });
}

fn rank(l: &Layout, g: usize) -> f64 {
    let gt = &l.gates[g];
    (if gt.real { 2.0 } else { 0.0 }) + (if gt.cls == HIGHWAY { 1.0 } else { 0.0 })
}

fn end_of(l: &Layout, g: usize) -> i32 {
    if l.gates[g].real || l.open_ends {
        g as i32
    } else {
        -1
    }
}

// The first stages: which street is the one through the town, None without any; `rest`: the gates it does not end at, in the order they join.
fn begin(l: &mut Layout, gates: &[Gate], spokes: i32, rest: &mut Vec<usize>) -> Option<usize> {
    let limit = l.limit;
    let open_ends = l.open_ends;
    // ---- 1. the gates, topped up so no side of town is left without a road ----
    for i in 0..gates.len() {
        let g = gates[i];
        l.gates.push(Gate { x: g.x, y: g.y, dx: g.dx, dy: g.dy, cls: g.cls, a: js_atan2(g.y, g.x), real: true });
    }
    if l.gates.len() == 0 {
        if spokes == 4 {
            let turns = [0.0, PI, PI / 2.0, -PI / 2.0];
            for i in 0..4 {
                fill_gate(l, turns[i]);
            }
        } else {
            for i in 0..spokes {
                fill_gate(l, (i as f64) * TAU / (spokes as f64));
            }
        }
    }
    let want = if open_ends { 4 } else { 2 };
    while l.gates.len() < want {
        if l.gates.len() == 0 {
            return None; // the JS throws here
        }
        let a = l.gates[0].a + PI + (l.rng.next() - 0.5) * 0.5;
        fill_gate(l, a);
    }

    // ---- 2. the through street: the most opposite pair of the biggest roads, curving through the centre ----
    let mut pair_i = 0usize;
    let mut pair_k = 1usize;
    let mut best_score = f64::NEG_INFINITY;
    let n_all = l.gates.len();
    for i in 0..n_all {
        for k in (i + 1)..n_all {
            let opposed = ang_diff(l.gates[i].a, l.gates[k].a);
            let score = opposed + (rank(l, i) + rank(l, k)) * 0.4 - (if opposed < 1.9 { 10.0 } else { 0.0 });
            if score > best_score {
                best_score = score;
                pair_i = i;
                pair_k = k;
            }
        }
    }
    let g0 = l.gates[pair_i];
    let g1 = l.gates[pair_k];
    let g0p = Pt { x: g0.x, y: g0.y };
    let g1p = Pt { x: g1.x, y: g1.y };
    let centre = Pt { x: 0.0, y: 0.0 };
    let axis = snap90(js_atan2(g1.y - g0.y, g1.x - g0.x));
    let core_half = (limit * 0.65).min(dist(g0p, centre) * 0.65).min(dist(g1p, centre) * 0.65);
    let mut through_pts: Vec<Pt> = Vec::new();
    if core_half >= 350.0 {
        let p0 = along(centre, axis + PI, core_half);
        let p1 = along(centre, axis, core_half);
        let first = curve(g0p, js_atan2(g0.dy, g0.dx), p0, axis + PI, 0.4);
        let n_mid = (((core_half * 2.0) / SAMPLE).ceil()).max(2.0);
        let second = curve(p1, axis, g1p, js_atan2(g1.dy, g1.dx), 0.4);
        for i in 0..first.len() {
            through_pts.push(first[i]);
        }
        let cnt = n_mid as usize;
        for i in 1..(cnt + 1) {
            through_pts.push(along(p0, axis, (core_half * 2.0 * (i as f64)) / n_mid));
        }
        for i in 1..second.len() {
            through_pts.push(second[i]);
        }
    } else {
        let first = curve(g0p, js_atan2(g0.dy, g0.dx), centre, axis + PI, 0.4);
        let second = curve(centre, axis, g1p, js_atan2(g1.dy, g1.dx), 0.4);
        for i in 0..first.len() {
            through_pts.push(first[i]);
        }
        for i in 1..second.len() {
            through_pts.push(second[i]);
        }
    }
    let e0 = end_of(l, pair_i);
    let e1 = end_of(l, pair_k);
    let through = add_street(l, through_pts, MAIN, e0, e1);

    for i in 0..n_all {
        if i != pair_i && i != pair_k {
            rest.push(i);
        }
    }
    for i in 1..rest.len() {
        let mut j = i;
        while j > 0 {
            let p = rest[j - 1];
            let q = rest[j];
            let mut v = rank(l, q) - rank(l, p);
            if v == 0.0 {
                v = l.gates[p].a - l.gates[q].a;
            }
            if v > 0.0 {
                rest.swap(j - 1, j);
                j -= 1;
            } else {
                break;
            }
        }
    }
    Some(through)
}

fn join_gate(l: &mut Layout, gi: usize) {
    let limit = l.limit;
    let g = l.gates[gi];
    let gp = Pt { x: g.x, y: g.y };
    let into = js_atan2(g.dy, g.dx);
    let mut best_score = 0.0;
    let mut best_pts: Vec<Pt> = Vec::new();
    let mut best_j: Option<Junction> = None;
    let reach_rs = [0.62, 1.0, 1.2];
    let gaps = [800.0, 450.0, 0.0];
    for pass in 0..3 {
        let reach_r = reach_rs[pass];
        let gap = gaps[pass];
        let n_streets = l.streets.len();
        for hi in 0..n_streets {
            let mut s = 200.0;
            while s < l.streets[hi].path.length - 200.0 {
                let p = at(&l.streets[hi].path, s);
                if !(js_hypot(p.x, p.y) > limit * reach_r) {
                    if let Some(j) = junction_at(l, hi, s) {
                        let jp = Pt { x: j.x, y: j.y };
                        let d = dist(gp, jp);
                        if !(d < 500.0) {
                            let side = (g.x - j.x) * -js_sin(j.heading) + (g.y - j.y) * js_cos(j.heading);
                            if !(side.abs() < d * 0.3) {
                                let square_on = j.heading + (if side > 0.0 { 1.0 } else { -1.0 }) * PI / 2.0;
                                let mut cands: Vec<(f64, f64)> = Vec::new();
                                if js_sin(square_on * 2.0).abs() < 1e-3 && d >= 900.0 {
                                    cands.push((0.0, (d * 0.45).min(limit * 0.45)));
                                }
                                cands.push((0.0, 0.0));
                                cands.push((0.3, 0.0));
                                cands.push((-0.3, 0.0));
                                for ci in 0..cands.len() {
                                    let tilt = cands[ci].0;
                                    let leg = cands[ci].1;
                                    let arrive = square_on + tilt;
                                    if !fits_junction(l, &j, arrive) {
                                        continue;
                                    }
                                    let mut pts: Vec<Pt>;
                                    if leg > 0.0 {
                                        let p_arm = along(jp, arrive, leg);
                                        let bend = curve(gp, into, p_arm, arrive, 0.42);
                                        let n_leg = ((leg / SAMPLE).ceil()).max(1.0);
                                        pts = bend;
                                        let cnt = n_leg as usize;
                                        for k in 1..(cnt + 1) {
                                            pts.push(along(p_arm, arrive + PI, leg * (k as f64) / n_leg));
                                        }
                                    } else {
                                        pts = curve(gp, into, jp, arrive, 0.42);
                                    }
                                    let radius = tightest(&pts);
                                    if radius < 500.0 {
                                        continue;
                                    }
                                    let score = d + js_hypot(j.x, j.y) * 0.7 + (2200.0 - radius).max(0.0) * 2.5 + tilt.abs() * 500.0 + wiggle(&pts) * 900.0
                                        - (if j.fresh { 0.0 } else { 350.0 })
                                        - (if leg > 0.0 { 250.0 } else { 0.0 });
                                    if best_j.is_some() && score >= best_score {
                                        continue;
                                    }
                                    let ends = [gp, jp];
                                    let hosts = [hi];
                                    if !is_clear(l, &pts, gap, &ends, &hosts) {
                                        continue;
                                    }
                                    best_score = score;
                                    best_pts = pts;
                                    best_j = Some(Junction { s: j.s, x: j.x, y: j.y, fresh: j.fresh, street: j.street, heading: j.heading });
                                }
                            }
                        }
                    }
                }
                s += 160.0;
            }
        }
        if best_j.is_some() {
            break;
        }
    }
    if best_j.is_none() {
        // no clean join anywhere: run straight at the nearest street and join where the line first meets one
        let mut hit_d = 0.0;
        let mut hit_host = 0usize;
        let mut hit_s = 0.0;
        let mut have = false;
        for hi in 0..l.streets.len() {
            let mut s = 0.0;
            while s <= l.streets[hi].path.length {
                let p = at(&l.streets[hi].path, s);
                let pp = Pt { x: p.x, y: p.y };
                if (!have || dist(gp, pp) < hit_d) && junction_at(l, hi, s).is_some() {
                    have = true;
                    hit_d = dist(gp, pp);
                    hit_host = hi;
                    hit_s = s;
                }
                s += 100.0;
            }
        }
        if !have {
            return; // the JS throws here
        }
        let j = junction_at(l, hit_host, hit_s).unwrap();
        best_pts = Vec::new();
        best_pts.push(Pt { x: g.x, y: g.y });
        best_pts.push(Pt { x: j.x, y: j.y });
        best_j = Some(j);
    }
    let bj = best_j.unwrap();
    let cls = if g.cls == HIGHWAY && g.real { MAIN } else { SIDE };
    let ge = end_of(l, gi);
    let arm = add_street(l, best_pts, cls, ge, -1);
    join(l, &bj);
    let len = l.streets[arm].path.length;
    add_cut(l, arm, len, bj.x, bj.y);
}
