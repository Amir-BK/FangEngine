// ruindraw - the shapes of a house that comes down (docs/design/destruction.md, "Houses"), for both renderers: the cracks that run up its walls, its
// pieces on their way down, and what lies there afterwards: the heap (as high as Ruin::top says, which is what one walks on), the pieces on and in it,
// the stubs of its walls and the small stuff. The pieces are cut out of the closed house as town::ghost_house draws it, so that every building comes
// down the same way, and the pieces that fall are the pieces that lie there. All of it follows from the house, its seed and its age.
//
// In this file a point is (u across the house, h over its base, v towards its front) from the middle of the footprint, in game units. That frame is the
// mirror image of the renderer's, so a face that looks out has its corners the other way round in it (`face`).

use fang::batch::{Batch, GRAIN_NONE};
use crate::mats::{MAT_BRICK, MAT_CONCRETE, MAT_DIRT, MAT_GLASS, MAT_INDOOR, MAT_LIT, MAT_PLASTER, MAT_SHINGLE, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::{atan2, cos, sin, Quat, Vec3};
use survival::{breaking, collapse};
use worldgen::hash::{hash2, hash_int, mixed};
use worldgen::terrain::Ctx;

use crate::breakwall::halves;
use crate::civic;
use crate::gfx::Pal;
use crate::housewalk::{self, to_local, to_world, Cut, GROUND_UP, OUTER_T};
use crate::ruins::{self, stuff_of, Ruin};
use crate::sites;
use crate::town::{self, HouseSpec};
use crate::world::World;

const WALL: u8 = 0; // what a piece is of
const ROOF: u8 = 1;
const CHIMNEY: u8 = 2;
const OTHER: u8 = 3;
const FLOOR: u8 = 4;
const INNER: u8 = 5;
const BEAM: u8 = 6;

const UP: f32 = GROUND_UP as f32; // the plinth's top, over the base
const COLUMN: f64 = 40.0; // a piece of wall is about so wide (as breakwall.rs breaks them), and three of them go to a storey
const ROOF_PANEL: f64 = 52.0; // a panel of the roof, about
const FLOOR_PANEL: f64 = 56.0; // and one of a floor
const WOOD_T: f32 = 4.0; // how thick a wooden wall is in pieces
const WALL_T: f32 = 11.0; // and one of brick, plaster or concrete
const ROOF_T: f32 = 7.0;
const STEP: f64 = 25.0; // the heap's surface is sampled so often,
const COARSE: f64 = 70.0; // and so from far off
const NEVER: f32 = -1000.0;

#[derive(Clone, Copy)]
struct Look {
    col: Color,
    mat: u8,
}

fn look(r: u8, g: u8, b: u8, mat: u8) -> Look {
    Look { col: Color::rgb(r, g, b), mat: mat }
}

// Triangles, three points each.
struct Soup {
    pts: Vec<Vec3>,
    look: Vec<Look>,
}

impl Soup {
    fn new() -> Soup {
        Soup { pts: Vec::new(), look: Vec::new() }
    }

    fn raw(&mut self, a: Vec3, b: Vec3, c: Vec3, l: Look) {
        self.pts.push(a);
        self.pts.push(b);
        self.pts.push(c);
        self.look.push(l);
    }

    // A triangle that looks towards `out`.
    fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, out: Vec3, l: Look) {
        if (b - a).cross(c - a).dot(out) > 0.0 {
            self.raw(a, c, b, l);
        } else {
            self.raw(a, b, c, l);
        }
    }

    fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, out: Vec3, l: Look) {
        self.tri(a, b, c, out, l);
        self.tri(a, c, d, out, l);
    }

    // A block from its corners: c[0..4] under, c[4..8] over them.
    fn solid(&mut self, c: &[Vec3; 8], sides: Look, top: Look) {
        let mut mid = Vec3::ZERO;
        for k in 0..8 {
            mid = mid + c[k] * 0.125;
        }
        let faces: [[usize; 4]; 6] = [[0, 1, 2, 3], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
        for n in 0..6 {
            let f = faces[n];
            let out = (c[f[0]] + c[f[1]] + c[f[2]] + c[f[3]]) * 0.25 - mid;
            self.quad(c[f[0]], c[f[1]], c[f[2]], c[f[3]], out, if n == 1 { top } else { sides });
        }
    }

    fn block(&mut self, lo: Vec3, hi: Vec3, sides: Look, top: Look) {
        let c = [
            Vec3::new(lo.x, lo.y, lo.z), Vec3::new(hi.x, lo.y, lo.z), Vec3::new(hi.x, lo.y, hi.z), Vec3::new(lo.x, lo.y, hi.z),
            Vec3::new(lo.x, hi.y, lo.z), Vec3::new(hi.x, hi.y, lo.z), Vec3::new(hi.x, hi.y, hi.z), Vec3::new(lo.x, hi.y, hi.z),
        ];
        self.solid(&c, sides, top);
    }
}

// What is left of a thing of this colour after a fire: black char, a little of what it was through it, here and there white ash. `burnt`: how much
// of the house burnt (Ruin::burnt); `n` and `salt` say which triangle, so that it stays as it is while the piece moves.
fn charred(col: Color, mat: u8, burnt: f32, n: usize, salt: f64) -> Color {
    if burnt <= 0.0 {
        return col;
    }
    let (h, g) = (mixed(n as f64, salt, 8801) as f32, mixed(n as f64, salt, 8802) as f32);
    let m = mat & 31;
    if h < 0.08 {
        col.mix(Color::rgb(186, 182, 174), 0.85 * burnt)
    } else if h < 0.2 {
        col.mix(Color::rgb(108, 102, 95), 0.85 * burnt)
    } else if m == MAT_WOOD {
        col.mix(Color::rgb(19, 15, 12), burnt * (0.86 + 0.12 * g))
    } else if m == MAT_BRICK || m == MAT_CONCRETE {
        // (masonry is sooty, not burnt)
        col.mix(Color::rgb(58, 48, 44), burnt * (0.45 + 0.35 * g))
    } else {
        col.mix(Color::rgb(33, 30, 28), burnt * (0.7 + 0.28 * g))
    }
}

// From the house's frame to the renderer's about (ox, oy).
struct Map {
    o: Vec3,
    a: Vec3,
    h: Vec3,
    f: Vec3,
    burnt: f32, // the house was, this much
    salt: f64,
}

impl Map {
    fn new(s: &HouseSpec, ox: f64, oy: f64) -> Map {
        let (x, y) = town::house_centre(s);
        let (fx, fy) = (s.fx as f32, s.fy as f32);
        Map {
            o: Vec3::new(((x - ox) * 0.01) as f32, (s.base * 0.01) as f32, ((y - oy) * 0.01) as f32),
            a: Vec3::new(-fy * 0.01, 0.0, fx * 0.01),
            h: Vec3::new(0.0, 0.01, 0.0),
            f: Vec3::new(fx * 0.01, 0.0, fy * 0.01),
            burnt: 0.0,
            salt: s.lcx + s.lcy,
        }
    }

    // As new(), of a house that has come down.
    fn of(r: &Ruin, ox: f64, oy: f64) -> Map {
        let mut map = Map::new(&r.spec, ox, oy);
        map.burnt = r.burnt as f32;
        map
    }

    fn at(&self, p: Vec3) -> Vec3 {
        self.o + self.way(p)
    }

    fn way(&self, p: Vec3) -> Vec3 {
        self.a * p.x + self.h * p.y + self.f * p.z
    }

    // The first `many` triangles of `s`, turned about their middle and put at `at`; `whole`: they still stand, with their panes, their lit
    // windows and the light of a room.
    fn emit(&self, out: &mut Batch, s: &Soup, many: usize, turn: Quat, at: Vec3, whole: bool) {
        // (the turn and the frame as one, so that a corner costs little: thousands of them go through here every frame of a fall)
        let o = self.at(at);
        let x = self.way(turn.rotate(Vec3::new(1.0, 0.0, 0.0)));
        let y = self.way(turn.rotate(Vec3::new(0.0, 1.0, 0.0)));
        let z = self.way(turn.rotate(Vec3::new(0.0, 0.0, 1.0)));
        let put = |p: Vec3| o + x * p.x + y * p.y + z * p.z;
        for t in 0..many {
            let l = s.look[t];
            if !whole && (l.mat & 31) == MAT_GLASS {
                continue;
            }
            out.mat = if whole { l.mat } else { l.mat & !(MAT_LIT | MAT_INDOOR) };
            out.grain = GRAIN_NONE;
            if self.burnt > 0.5 {
                out.mat &= !MAT_LIT;
            }
            let col = charred(l.col, l.mat, self.burnt, t, self.salt + s.pts[0].x as f64);
            out.add_tri_pts(put(s.pts[t * 3]), put(s.pts[t * 3 + 1]), put(s.pts[t * 3 + 2]), col);
        }
    }
}

struct Piece {
    soup: Soup,   // about its middle
    full: f32,    // the heap where it lies (sample)
    off: f32,
    shell: usize, // its first so many triangles are the house as it stood; the others, its back and broken edges, show once it moves
    c0: Vec3,     // its middle as it stood
    rest: Vec3,   // and as it lies
    turn: Quat,   // how it lies
    low: f32,     // the lowest it hung as it stood
    after: f32,   // seconds after the first piece that it gives way
    faster: f32,  // times a free fall, so that the high ones are down in time
    ground: bool, // of the ground floor: it tips about its foot
    kind: u8,
    side: i32, // of a wall: 0 back, 1 front, 2 and 3 the ends
    id: i32,   // of its cell, for what is drawn by chance: the same however the house was cut
    lost: bool, // it comes to lie under the rubble, and is not drawn once it is there
}

// A house taken to pieces.
pub struct Broken {
    pieces: Vec<Piece>,
    stubs: Soup,  // what stays standing, the plinth with it
    stay: Soup,   // and what was never part of the walls: the steps
    inside: Soup, // what an open house had within, as it stood: there until the walls are over it
    litter: Soup, // the small stuff on the heap
    weak: usize,  // the side that gives way first
    pub holes: usize, // as many pieces were out of its walls
    open: bool,       // and it was cut as it is drawn open
    baked: bool,      // burnt char colours have been baked into the soups once
    mound: Option<Mound>,
    job: Option<Job>, // the work that is left
}

fn coord(p: Vec3, axis: usize) -> f32 {
    if axis == 0 { p.x } else if axis == 1 { p.y } else { p.z }
}

// A flat piece cut along the planes of each axis.
fn cut_up(tri: [Vec3; 3], planes: &[Vec<f32>; 3]) -> Vec<Vec<Vec3>> {
    let mut parts: Vec<Vec<Vec3>> = Vec::new();
    parts.push(tri.to_vec());
    for axis in 0..3 {
        let (a, b, c) = (coord(tri[0], axis), coord(tri[1], axis), coord(tri[2], axis));
        let (least, most) = (a.min(b).min(c), a.max(b).max(c));
        for n in 0..planes[axis].len() {
            let at = planes[axis][n];
            if most <= at + 0.05 || least >= at - 0.05 {
                continue;
            }
            let mut next: Vec<Vec<Vec3>> = Vec::new();
            for p in parts {
                let mut lo = f32::MAX;
                let mut hi = f32::MIN;
                for q in p.iter() {
                    lo = lo.min(coord(*q, axis));
                    hi = hi.max(coord(*q, axis));
                }
                if hi <= at + 0.05 || lo >= at - 0.05 {
                    next.push(p);
                    continue;
                }
                let (over, under) = halves(&p, &|q| coord(q, axis) - at);
                if over.len() >= 3 {
                    next.push(over);
                }
                if under.len() >= 3 {
                    next.push(under);
                }
            }
            parts = next;
        }
    }
    parts
}

fn middle(p: &Vec<Vec3>) -> Vec3 {
    let mut m = Vec3::ZERO;
    for q in p.iter() {
        m = m + *q;
    }
    m * (1.0 / (p.len() as f32))
}

fn below(planes: &Vec<f32>, x: f32) -> i32 {
    let mut n = 0;
    for p in planes.iter() {
        if *p < x {
            n += 1;
        }
    }
    n
}

// Planes from lo to hi about `step` apart.
fn even(lo: f64, hi: f64, step: f64) -> Vec<f32> {
    let n = (((hi - lo) / step) + 0.5).floor().max(1.0) as i32;
    let mut out = Vec::new();
    for k in 1..n {
        out.push((lo + (hi - lo) * (k as f64) / (n as f64)) as f32);
    }
    out
}

// What is left of a flat piece of a wall outside the stretch [t0, t1] by [h0, h1..h1_end] of it.
fn less_stretch(p: Vec<Vec3>, axis: usize, g: &Gone, out: &mut Vec<Vec<Vec3>>) {
    let mut rest = p;
    let sloped = (g.h1 - g.h1_end).abs() > 0.01 && g.t1 - g.t0 > 0.1;
    let span = (g.t1 - g.t0).max(0.1);
    for edge in 0..4 {
        let (over, under) = if edge < 2 {
            let at = if edge == 0 { g.t0 } else { g.t1 };
            halves(&rest, &|q| coord(q, axis) - at)
        } else if edge == 2 && sloped {
            halves(&rest, &|q| {
                let f = ((coord(q, axis) - g.t0) / span).max(0.0).min(1.0);
                q.y - (g.h1 + (g.h1_end - g.h1) * f)
            })
        } else {
            let at = if edge == 2 { g.h1 } else { g.h0 };
            halves(&rest, &|q| q.y - at)
        };
        // past t0 and short of t1, under h1 and over h0 is in it
        let (keep, on) = if edge == 0 || edge == 3 { (under, over) } else { (over, under) };
        if keep.len() >= 3 {
            out.push(keep);
        }
        if on.len() < 3 {
            return;
        }
        rest = on;
    }
}

// A part of a wall that is not there any more: broken out before, or left standing.
struct Gone {
    side: i32,
    t0: f32,
    t1: f32,
    h0: f32,
    h1: f32,
    h1_end: f32, // height at t1 (equals h1 for level tops/holes)
    hole: bool,
}

struct Cell {
    key: (u8, i32, i32, i32, i32), // kind, side, and its place in the grid
    soup: Soup,
    shell: usize,                  // as in Piece; 0: all of it
    skin: Vec<(f32, f32)>, // the corners of what it has of a wall's face, along and up
}

// The cells, and where each is by its key.
struct Cells {
    list: Vec<Cell>,
    index: Vec<((u8, i32, i32, i32, i32), usize)>, // in the keys' order
}

fn cell(cells: &mut Cells, key: (u8, i32, i32, i32, i32)) -> usize {
    match cells.index.binary_search_by(|e| e.0.cmp(&key)) {
        Ok(i) => cells.index[i].1,
        Err(i) => {
            let n = cells.list.len();
            cells.index.insert(i, (key, n));
            cells.list.push(Cell { key: key, soup: Soup::new(), shell: 0, skin: Vec::new() });
            n
        }
    }
}

// A flat shape without dents into its cell.
fn fan(cells: &mut Cells, key: (u8, i32, i32, i32, i32), p: &Vec<Vec3>, l: Look) {
    if p.len() < 3 {
        return;
    }
    let at = cell(cells, key);
    for m in 2..p.len() {
        cells.list[at].soup.raw(p[0], p[m - 1], p[m], l);
    }
}

// The point at (t along the wall, h) of side `side`, `depth` in from its outer face.
fn on_wall(w: f32, d: f32, side: i32, t: f32, h: f32, depth: f32) -> Vec3 {
    if side == 0 {
        Vec3::new(t, h, -0.5 * d + depth)
    } else if side == 1 {
        Vec3::new(t, h, 0.5 * d - depth)
    } else if side == 2 {
        Vec3::new(-0.5 * w + depth, h, t)
    } else {
        Vec3::new(0.5 * w - depth, h, t)
    }
}

fn outward(side: i32) -> Vec3 {
    if side == 0 {
        Vec3::new(0.0, 0.0, -1.0)
    } else if side == 1 {
        Vec3::new(0.0, 0.0, 1.0)
    } else if side == 2 {
        Vec3::new(-1.0, 0.0, 0.0)
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    }
}

// The corners of the smallest shape without dents round the points.
fn hull(points: &Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    let mut p = points.clone();
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let turns = |o: (f32, f32), a: (f32, f32), b: (f32, f32)| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
    let mut out: Vec<(f32, f32)> = Vec::new();
    for half in 0..2 {
        let start = out.len();
        for k in 0..p.len() {
            let q = if half == 0 { p[k] } else { p[p.len() - 1 - k] };
            while out.len() >= start + 2 && turns(out[out.len() - 2], out[out.len() - 1], q) <= 0.5 {
                out.pop();
            }
            out.push(q);
        }
        out.pop();
    }
    out
}

fn wall_t(stuff: u8) -> f32 {
    if stuff == breaking::SIDING { WOOD_T } else { WALL_T }
}

// The inside of a wall of colour `wall`: its back, and its broken edges.
fn inside_of(stuff: u8, wall: Color) -> (Look, Look) {
    if stuff == breaking::SIDING {
        (look(172, 138, 96, MAT_WOOD), look(204, 172, 122, MAT_WOOD))
    } else if stuff == breaking::BRICK {
        // (the brick pattern makes brick of the wall's own colour, as on the house)
        (Look { col: wall.scaled(0.86), mat: MAT_BRICK }, Look { col: wall, mat: MAT_BRICK })
    } else if stuff == breaking::CONCRETE {
        (look(146, 144, 138, MAT_CONCRETE), look(178, 175, 166, MAT_CONCRETE))
    } else {
        (look(170, 164, 152, MAT_PLASTER), look(214, 208, 196, MAT_PLASTER))
    }
}

// The stubs as stretches of the four walls: along, and how high. The broken top is three teeth.
fn stumps(r: &Ruin) -> Vec<Gone> {
    let s = &r.spec;
    let fm = s.front_b - s.d * 0.5;
    let (hw, hd) = (s.w * 0.5, s.d * 0.5);
    let list = r.stubs();
    let mut out: Vec<Gone> = Vec::new();
    for n in 0..list.len() {
        let b = list[n];
        let (u0, u1, v0, v1) = (b.a0 - s.shift, b.a1 - s.shift, b.f0 - fm, b.f1 - fm);
        let top = b.z1 - s.base;
        let side = if u1 - u0 > OUTER_T + 0.1 { if v0 + v1 < 0.0 { 0 } else { 1 } } else if u0 + u1 < 0.0 { 2 } else { 3 };
        let (mut t0, mut t1) = if side < 2 { (u0, u1) } else { (v0, v1) };
        let half = if side < 2 { hw } else { hd };
        // which end of it is at a corner: -1, 1, or 0 for one in the middle of a wall
        let at = if t0 <= -half + OUTER_T + 0.1 { -1 } else if t1 >= half - OUTER_T - 0.1 { 1 } else { 0 };
        // a stretch of an end wall begins behind the front or back wall's thickness, which is that one's there (its end face)
        if side >= 2 && n < 8 && at != 0 {
            let first = list[n - 1].z1 - s.base;
            let (c0, c1) = if at < 0 { (-hd, -hd + OUTER_T) } else { (hd - OUTER_T, hd) };
            out.push(Gone { side: side, t0: c0 as f32, t1: c1 as f32, h0: UP, h1: first as f32, h1_end: first as f32, hole: false });
            if at < 0 {
                t0 = -hd + OUTER_T;
            } else {
                t1 = hd - OUTER_T;
            }
        }
        // five sloped teeth of odd widths: the corner stays highest, interior edges join with gentle jagged slopes instead of flat steps
        let mut pts_t = [0.0f64; 6];
        let mut pts_h = [0.0f64; 6];
        pts_t[0] = t0;
        for k in 0..5 {
            pts_t[k + 1] = if k == 4 { t1 } else { t0 + (t1 - t0) * ((k + 1) as f64 + 0.7 * (r.draw((n as i32) * 5 + (k as i32), 21) - 0.5)) / 5.0 };
        }
        for k in 0..6 {
            let full = (at < 0 && k == 0) || (at > 0 && k == 5) || (at == 0 && (k == 2 || k == 3));
            let down = if full {
                0.0
            } else if k % 2 == 1 {
                10.0 + 13.0 * r.draw((n as i32) * 6 + (k as i32), 20)
            } else {
                2.0 + 10.0 * r.draw((n as i32) * 6 + (k as i32), 20)
            };
            pts_h[k] = (top - down).max(GROUND_UP + 8.0);
        }
        for k in 0..5 {
            let h0_seg = pts_h[k];
            let mut h1_seg = pts_h[k + 1];
            // occasional small jagged masonry notch between adjacent teeth
            if r.stuff != breaking::SIDING && r.draw((n as i32) * 7 + (k as i32), 22) < 0.35 {
                let shift = (r.draw((n as i32) * 7 + (k as i32), 23) - 0.5) * 7.0;
                h1_seg = (h1_seg + shift).max(GROUND_UP + 8.0).min(top);
            }
            out.push(Gone { side: side, t0: pts_t[k] as f32, t1: pts_t[k + 1] as f32, h0: UP, h1: h0_seg as f32, h1_end: h1_seg as f32, hole: false });
        }
    }
    out
}

// What stands: the stubs, inside and out, and the plinth they stand on.
fn standing(r: &Ruin, pal: &Pal, out: &mut Soup) {
    let s = &r.spec;
    let (w, d) = (s.w as f32, s.d as f32);
    let wall = Look { col: civic::wall_colour(pal, s), mat: town::wall_material(s) };
    let (back, rim) = inside_of(r.stuff, wall.col);
    let plinth = Look { col: pal.plinth, mat: MAT_CONCRETE };
    let low = (r.foot - s.base) as f32;
    for side in 0..4 {
        let half = 0.5 * if side < 2 { w } else { d };
        let n = outward(side);
        let p = |t: f32, h: f32| on_wall(w, d, side, t, h, 0.0);
        out.quad(p(-half, low), p(half, low), p(half, UP), p(-half, UP), n, plinth);
    }
    for g in stumps(r).iter() {
        let side = g.side;
        let half = 0.5 * if side < 2 { w } else { d };
        let t = OUTER_T as f32;
        // (the ends of the end walls are the front and back walls' own)
        if side >= 2 && (g.t0 < -half + t - 0.1 || g.t1 > half - t + 0.1) {
            continue;
        }
        let n = outward(side);
        let along = if side < 2 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 0.0, 1.0) };
        let p = |a: f32, h: f32, depth: f32| on_wall(w, d, side, a, h, depth);
        out.quad(p(g.t0, UP, 0.0), p(g.t1, UP, 0.0), p(g.t1, g.h1_end, 0.0), p(g.t0, g.h1, 0.0), n, wall);
        out.quad(p(g.t0, UP, t), p(g.t1, UP, t), p(g.t1, g.h1_end, t), p(g.t0, g.h1, t), n * -1.0, back);
        out.quad(p(g.t0, g.h1, 0.0), p(g.t1, g.h1_end, 0.0), p(g.t1, g.h1_end, t), p(g.t0, g.h1, t), Vec3::new(0.0, 1.0, 0.0), rim);
        let first = if side < 2 && g.t0 < -half + 0.1 { wall } else { back };
        let last = if side < 2 && g.t1 > half - 0.1 { wall } else { back };
        out.quad(p(g.t0, UP, 0.0), p(g.t0, g.h1, 0.0), p(g.t0, g.h1, t), p(g.t0, UP, t), along * -1.0, first);
        out.quad(p(g.t1, UP, 0.0), p(g.t1, g.h1_end, 0.0), p(g.t1, g.h1_end, t), p(g.t1, UP, t), along, last);
    }
}

fn is_open(world: &World, s: &HouseSpec) -> bool {
    world.slots.iter().any(|c| c.live && c.open.iter().any(|h| h.spec.lcx == s.lcx && h.spec.lcy == s.lcy))
}

// The house as it stands, as the renderer is given it: drawn open where it is open now, else closed.
fn ghost(world: &mut World, r: &Ruin) -> Batch {
    let s = &r.spec;
    let mut b = Batch::new();
    let open = is_open(world, s);
    // (its plan is put aside when it gives way: ruins.rs raze)
    let kept = if open { world.ruins.within.iter().find(|p| p.x == s.lcx && p.y == s.lcy) } else { None };
    let plan = match kept {
        Some(p) => Some(p),
        None => if open { housewalk::find_plan(&world.plans, s).map(|i| &world.plans[i]) } else { None },
    };
    let ctx = Ctx::new(&world.seed, &mut world.cache, r.own.0, r.own.1);
    match plan {
        Some(p) if housewalk::fits(s, &p.plan) => {
            town::add_open_house(&mut b, &ctx, &world.pal, r.x, r.y, s, p, &world.doors);
        }
        _ => town::ghost_house(&mut b, &ctx, &world.pal, r.x, r.y, s, world.doors.worked),
    }
    // what a tree had broken out of its roof stays out of its pieces
    crate::roofcut::cut(&mut b, 0, &town::Frame { x: s.lcx - r.x, y: s.lcy - r.y, fx: s.fx, fy: s.fy }, s, &r.roofs);
    b
}

// Its triangles from `from` to `to`, in the house's frame. What an open one has within goes into `inside`, but for what sits flat in an outer
// wall (a shut door): the floors and inner walls of the heap are made here (`within`).
fn turn_in(r: &Ruin, b: &Batch, from: usize, to: usize, out: &mut Soup, inside: &mut Soup) {
    let s = &r.spec;
    let fm = s.front_b - s.d * 0.5;
    let (hw, hd) = ((s.w * 0.5) as f32, (s.d * 0.5) as f32);
    for t in from..to {
        let mut p = [Vec3::ZERO; 3];
        for k in 0..3 {
            let q = b.positions[b.indices[t * 3 + k] as usize];
            let (a, f) = to_local(s, (q.x as f64) * 100.0 + r.x, (q.z as f64) * 100.0 + r.y);
            p[k] = Vec3::new((a - s.shift) as f32, ((q.y as f64) * 100.0 - s.base) as f32, (f - fm) as f32);
        }
        let l = Look { col: b.colors[t], mat: b.mats[t] };
        if (l.mat & MAT_INDOOR) != 0 {
            let near = |x: f32, half: f32| x.abs() > half - 13.0;
            let flat = (near(p[0].x, hw) && near(p[1].x, hw) && near(p[2].x, hw)) || (near(p[0].z, hd) && near(p[1].z, hd) && near(p[2].z, hd));
            if !flat || (l.mat & 31) != MAT_WOOD {
                inside.raw(p[0], p[1], p[2], l);
                continue;
            }
        }
        out.raw(p[0], p[1], p[2], l);
    }
}

fn root(up: &mut Vec<usize>, mut i: usize) -> usize {
    while up[i] != i {
        up[i] = up[up[i]];
        i = up[i];
    }
    i
}

// The triangles that hang together by their corners (a window and its frame, a post): for each the number of its bunch.
fn bunches(s: &Soup) -> Vec<usize> {
    let n = s.look.len();
    let mut up: Vec<usize> = Vec::new();
    for t in 0..n {
        up.push(t);
    }
    let mut at: Vec<(i32, i32, i32, usize)> = Vec::new();
    for t in 0..n {
        for k in 0..3 {
            let p = s.pts[t * 3 + k];
            at.push(((p.x * 4.0).round() as i32, (p.y * 4.0).round() as i32, (p.z * 4.0).round() as i32, t));
        }
    }
    at.sort();
    for k in 1..at.len() {
        if at[k].0 == at[k - 1].0 && at[k].1 == at[k - 1].1 && at[k].2 == at[k - 1].2 {
            let (a, b) = (root(&mut up, at[k].3), root(&mut up, at[k - 1].3));
            up[a] = b;
        }
    }
    let mut out: Vec<usize> = Vec::new();
    for t in 0..n {
        out.push(root(&mut up, t));
    }
    out
}

// The grid a house is cut by.
struct Grid {
    w: f32,
    d: f32,
    top: f32, // of the walls, over the base
    wall: Vec<[Vec<f32>; 3]>, // for each side
    roof: [Vec<f32>; 3],
    rest: [Vec<f32>; 3],
}

impl Grid {
    fn new(s: &HouseSpec) -> Grid {
        let (w, d) = (s.w, s.d);
        let top = s.top() - s.base;
        let storey = sites::storey(s.civic);
        let seed = hash_int(s.lcx.floor() as i32, s.lcy.floor() as i32) as i32;
        let mut wall: Vec<[Vec<f32>; 3]> = Vec::new();
        for side in 0..4 {
            let len = if side < 2 { w } else { d };
            let mut along = even(-0.5 * len, 0.5 * len, COLUMN);
            for k in 0..along.len() {
                let lo_lim = if k == 0 { -0.5 * len as f32 + 12.0 } else { along[k - 1] + 16.0 };
                let hi_lim = if k + 1 == along.len() { 0.5 * len as f32 - 12.0 } else { along[k + 1] - 16.0 };
                if lo_lim < hi_lim {
                    let j = 14.0 * (hash2(seed, side * 37 + k as i32, 85) as f32 - 0.5);
                    along[k] = (along[k] + j).max(lo_lim).min(hi_lim);
                }
            }
            let mut up: Vec<f32> = Vec::new();
            let mut h = GROUND_UP;
            let high = top + 0.5 * w.max(d);
            let mut row_i = 0i32;
            while h < high {
                let mut at = h as f32;
                if row_i > 0 {
                    at += 8.0 * (hash2(seed, side * 53 + row_i, 86) as f32 - 0.5);
                }
                up.push(at);
                h += storey / 3.0;
                row_i += 1;
            }
            up.push(UP);
            let mut planes = [Vec::new(), up, Vec::new()];
            planes[if side < 2 { 0 } else { 2 }] = along;
            wall.push(planes);
        }
        // no panel lies across the ridge
        let mut ru = even(-0.5 * w - 30.0, 0.5 * w + 30.0, ROOF_PANEL);
        let mut rv = even(-0.5 * d - 30.0, 0.5 * d + 30.0, ROOF_PANEL);
        // of odd sizes
        for k in 0..ru.len() {
            ru[k] += 14.0 * (hash2(seed, k as i32, 87) as f32 - 0.5);
        }
        for k in 0..rv.len() {
            rv[k] += 14.0 * (hash2(seed, k as i32, 89) as f32 - 0.5);
        }
        if s.pitched {
            if s.ridge_lat {
                rv.retain(|p| p.abs() > 20.0);
                rv.push(0.0);
            } else {
                ru.retain(|p| p.abs() > 20.0);
                ru.push(0.0);
            }
        }
        let roof = [ru, Vec::new(), rv];
        let rest = [even(-0.5 * w, 0.5 * w, FLOOR_PANEL), even(0.0, top + 0.5 * w.max(d), 50.0), even(-0.5 * d, 0.5 * d, FLOOR_PANEL)];
        Grid { w: w as f32, d: d as f32, top: top as f32, wall: wall, roof: roof, rest: rest }
    }

    // The wall that something with its middle at `c` is on, None: away from the walls.
    fn side_of(&self, c: Vec3) -> Option<i32> {
        let du = c.x.abs() - 0.5 * self.w;
        let dv = c.z.abs() - 0.5 * self.d;
        if du.max(dv) > 14.0 {
            return None;
        }
        if du > -14.0 && du >= dv {
            Some(if c.x < 0.0 { 2 } else { 3 })
        } else if dv > -14.0 {
            Some(if c.z < 0.0 { 0 } else { 1 })
        } else {
            None
        }
    }

    // Puts a flat piece of kind `kind` into its cell.
    fn put(&self, cells: &mut Cells, kind: u8, side: i32, part: &Vec<Vec3>, l: Look, gone: &Vec<Gone>, skin: bool) {
        let c = middle(part);
        let planes = if kind == WALL { &self.wall[side as usize] } else if kind == ROOF { &self.roof } else { &self.rest };
        if kind == ROOF && !skin {
            // of a panel a corner is often broken off, and what is left is in two along an odd line through it
            let i = below(&planes[0], c.x);
            let k = below(&planes[2], c.z);
            let edge = |p: &Vec<f32>, n: i32, lo: f32, hi: f32| if n <= 0 { lo } else if n as usize > p.len() { hi } else { p[n as usize - 1] };
            let (u0, u1) = (edge(&planes[0], i, -0.5 * self.w - 30.0, 0.5 * self.w + 30.0), edge(&planes[0], i + 1, -0.5 * self.w - 30.0, 0.5 * self.w + 30.0));
            let (v0, v1) = (edge(&planes[2], k, -0.5 * self.d - 30.0, 0.5 * self.d + 30.0), edge(&planes[2], k + 1, -0.5 * self.d - 30.0, 0.5 * self.d + 30.0));
            let mut rest = part.clone();
            let chip = hash2(i * 67 + k, side + 9, 92) as f32;
            if chip < 0.45 {
                let which = (hash2(i * 71 + k, side + 9, 93) * 4.0) as i32;
                let (cu, su) = (if which % 2 == 0 { u0 } else { u1 }, if which % 2 == 0 { 1.0 } else { -1.0 });
                let (cv, sv) = (if which / 2 == 0 { v0 } else { v1 }, if which / 2 == 0 { 1.0 } else { -1.0 });
                let off = 16.0 + 36.0 * chip;
                let (left, corner) = halves(&rest, &|q| (q.x - cu) * su + (q.z - cv) * sv - off);
                fan(cells, (ROOF, side, i, 2, k), &corner, l);
                rest = left;
            }
            let draw = hash2(i * 61 + k, side + 7, 91) as f32;
            if draw < 0.7 {
                let a = 45.0 * draw;
                let (cu, su) = (cos(a), sin(a));
                let (mu, mv) = (0.5 * (u0 + u1), 0.5 * (v0 + v1));
                let (one, other) = halves(&rest, &|q| (q.x - mu) * cu + (q.z - mv) * su);
                fan(cells, (ROOF, side, i, 0, k), &one, l);
                fan(cells, (ROOF, side, i, 1, k), &other, l);
            } else {
                fan(cells, (ROOF, side, i, 0, k), &rest, l);
            }
            return;
        }
        // a wall's cells go by the place along and up it
        let key = if kind == WALL {
            let along = if side < 2 { 0 } else { 2 };
            (WALL, side, below(&planes[along], coord(c, along)), below(&planes[1], c.y), 0)
        } else {
            (kind, side, below(&planes[0], c.x), below(&planes[1], c.y), below(&planes[2], c.z))
        };
        // of a wall only what neither stays standing nor was broken out before
        let mut left: Vec<Vec<Vec3>> = Vec::new();
        left.push(part.clone());
        if kind == WALL {
            for g in gone.iter() {
                if g.side == side && (skin || g.hole) {
                    let mut next: Vec<Vec<Vec3>> = Vec::new();
                    for p in left {
                        less_stretch(p, if side < 2 { 0 } else { 2 }, g, &mut next);
                    }
                    left = next;
                }
            }
        }
        if left.is_empty() {
            return;
        }
        if kind == WALL {
            let along_i = if side < 2 { 0 } else { 2 };
            let ci = key.2;
            let cy = key.3;
            let draw = hash2(ci * 59 + cy, side + 11, 94) as f32;
            if draw < 0.55 {
                let sign = if hash2(ci * 61 + cy, side + 13, 95) < 0.5 { 1.0 } else { -1.0 };
                let ang = sign * (0.44 + 0.69 * (draw / 0.55)); // 25..65 degrees
                let (cu, su) = (cos(ang), sin(ang));
                // cell center from wall plane bounds so adjacent triangles in the same cell share the exact fracture line
                let u_planes = &planes[along_i];
                let h_planes = &planes[1];
                let half_len = 0.5 * if side < 2 { self.w } else { self.d };
                let u0 = if ci <= 0 { -half_len } else if ci as usize > u_planes.len() { half_len } else { u_planes[ci as usize - 1] };
                let u1 = if ci + 1 <= 0 { -half_len } else if (ci + 1) as usize > u_planes.len() { half_len } else { u_planes[ci as usize] };
                let h0 = if cy <= 0 { 0.0 } else if cy as usize > h_planes.len() { self.top } else { h_planes[cy as usize - 1] };
                let h1 = if cy + 1 <= 0 { 0.0 } else if (cy + 1) as usize > h_planes.len() { self.top } else { h_planes[cy as usize] };
                let (mu, mh) = (0.5 * (u0 + u1), 0.5 * (h0 + h1));
                for piece in left.iter() {
                    let (one, other) = halves(piece, &|q| (coord(q, along_i) - mu) * cu + (q.y - mh) * su);
                    for (slot, poly) in [(0, &one), (1, &other)] {
                        if poly.len() < 3 {
                            continue;
                        }
                        let n = cell(cells, (WALL, side, ci, cy, slot));
                        for k in 2..poly.len() {
                            cells.list[n].soup.raw(poly[0], poly[k - 1], poly[k], l);
                        }
                        if skin {
                            for p in poly.iter() {
                                cells.list[n].skin.push((if side < 2 { p.x } else { p.z }, p.y));
                            }
                        }
                    }
                }
                return;
            }
        }
        let n = cell(cells, key);
        for part in left.iter() {
            for k in 2..part.len() {
                cells.list[n].soup.raw(part[0], part[k - 1], part[k], l);
            }
            if skin {
                for p in part.iter() {
                    cells.list[n].skin.push((if side < 2 { p.x } else { p.z }, p.y));
                }
            }
        }
    }

    fn cut_into(&self, cells: &mut Cells, kind: u8, side: i32, tri: [Vec3; 3], l: Look, gone: &Vec<Gone>, skin: bool) {
        let planes = if kind == WALL { &self.wall[side as usize] } else if kind == ROOF { &self.roof } else { &self.rest };
        for part in cut_up(tri, planes).iter() {
            self.put(cells, kind, side, part, l, gone, skin);
        }
    }
}

// Sorts the house's triangles from `from` to `to` into cells: its walls' faces and its roof cut by the grid, what is not one of those into `loose`,
// and the plinth left where it is.
fn sort_faces(g: &Grid, house: &Soup, from: usize, to: usize, gone: &Vec<Gone>, cells: &mut Cells, stay: &mut Soup, loose: &mut Soup) {
    let (hw, hd) = (0.5 * g.w, 0.5 * g.d);
    for t in from..to {
        let l = house.look[t];
        let p = [house.pts[t * 3], house.pts[t * 3 + 1], house.pts[t * 3 + 2]];
        let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
        if p[0].y.max(p[1].y).max(p[2].y) <= UP + 0.5 {
            // the plinth and what is under its top: what stands out before the walls stays
            if c.x.abs() > hw + 2.0 || c.z.abs() > hd + 2.0 {
                stay.raw(p[0], p[1], p[2], l);
            }
            continue;
        }
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalized();
        let slope = normal.y.abs();
        let tiles = (l.mat & 31) == MAT_SHINGLE || (l.mat & 31) == MAT_TILE;
        if tiles || (slope > 0.25 && slope < 0.99 && c.y > g.top - 30.0) || (slope >= 0.99 && c.y > g.top - 2.0 && c.y < g.top + 8.0) {
            g.cut_into(cells, ROOF, -1, p, l, gone, false);
            continue;
        }
        let mut side = -1;
        for k in 0..4 {
            let axis = if k < 2 { 2 } else { 0 };
            let edge = if k == 0 { -hd } else if k == 1 { hd } else if k == 2 { -hw } else { hw };
            if (coord(p[0], axis) - edge).abs() < 0.3 && (coord(p[1], axis) - edge).abs() < 0.3 && (coord(p[2], axis) - edge).abs() < 0.3 && slope < 0.1 {
                side = k;
            }
        }
        if side >= 0 {
            g.cut_into(cells, WALL, side, p, l, gone, true);
        } else {
            loose.raw(p[0], p[1], p[2], l);
        }
    }
}

// The box of each bunch of `loose`, at the number of the bunch.
fn boxes(loose: &Soup, bunch: &Vec<usize>) -> Vec<(Vec3, Vec3)> {
    let n = loose.look.len();
    let mut out: Vec<(Vec3, Vec3)> = Vec::new();
    for _t in 0..n {
        out.push((Vec3::new(f32::MAX, f32::MAX, f32::MAX), Vec3::new(f32::MIN, f32::MIN, f32::MIN)));
    }
    for t in 0..n {
        let b = bunch[t];
        for k in 0..3 {
            let p = loose.pts[t * 3 + k];
            let (lo, hi) = out[b];
            out[b] = (Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)), Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)));
        }
    }
    out
}

// What is small of `loose` from `from` to `to` is kept whole in its cell, what is long is cut, and the chimney is noted to be made anew as blocks.
fn sort_loose(g: &Grid, loose: &Soup, bunch: &Vec<usize>, around: &Vec<(Vec3, Vec3)>, from: usize, to: usize, gone: &Vec<Gone>, cells: &mut Cells, chimneys: &mut Vec<(Vec3, Vec3, Look)>) {
    let (hw, hd) = (0.5 * g.w, 0.5 * g.d);
    for t in from..to {
        let b = bunch[t];
        let l = loose.look[t];
        let p = [loose.pts[t * 3], loose.pts[t * 3 + 1], loose.pts[t * 3 + 2]];
        let (lo, hi) = around[b];
        let c = (lo + hi) * 0.5;
        let size = hi - lo;
        let inside = c.x.abs() < hw - 12.0 && c.z.abs() < hd - 12.0;
        let stone = (l.mat & 31) == MAT_BRICK || (l.mat & 31) == MAT_CONCRETE;
        if stone && inside && c.y > g.top + 4.0 && size.x < 60.0 && size.z < 60.0 {
            if t == b {
                chimneys.push((lo, hi, l));
            }
            continue;
        }
        let out = c.x.abs() > hw + 8.0 || c.z.abs() > hd + 8.0;
        let (kind, side) = if c.y > g.top - 6.0 || (out && c.y > g.top - 40.0) {
            (ROOF, -1)
        } else {
            match g.side_of(c) {
                Some(s) => (WALL, s),
                None => (OTHER, -1),
            }
        };
        if size.x.max(size.y).max(size.z) < 90.0 {
            // whole, with the piece its middle is in
            let planes = if kind == WALL { &g.wall[side as usize] } else if kind == ROOF { &g.roof } else { &g.rest };
            let at = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
            if kind == WALL && gone.iter().any(|x| x.hole && x.side == side && (if side < 2 { at.x } else { at.z }) > x.t0 && (if side < 2 { at.x } else { at.z }) < x.t1 && at.y > x.h0 && at.y < x.h1) {
                continue;
            }
            let key = if kind == WALL {
                let along = if side < 2 { 0 } else { 2 };
                (WALL, side, below(&planes[along], coord(c, along)), below(&planes[1], c.y), 0)
            } else {
                (kind, side, below(&planes[0], c.x), below(&planes[1], c.y), below(&planes[2], c.z))
            };
            let i = cell(cells, key);
            cells.list[i].soup.raw(p[0], p[1], p[2], l);
        } else {
            g.cut_into(cells, kind, side, p, l, gone, false);
        }
    }
}

// A wall's piece is not a sheet of paper: a back behind its face, and the broken edges round it.
fn thicken_wall(g: &Grid, c: &mut Cell, stuff: u8, wall: Color) {
    if c.skin.len() < 3 {
        return;
    }
    let side = c.key.1;
    let ring = hull(&c.skin);
    if ring.len() < 3 {
        return;
    }
    let (back, rim) = inside_of(stuff, wall);
    let deep = wall_t(stuff);
    c.shell = c.soup.look.len();
    let n = outward(side);
    let p = |q: (f32, f32), depth: f32| on_wall(g.w, g.d, side, q.0, q.1, depth);
    let mut mid = (0.0, 0.0);
    for q in ring.iter() {
        mid = (mid.0 + q.0 / (ring.len() as f32), mid.1 + q.1 / (ring.len() as f32));
    }
    // slightly inset/shear the back-face ring so fracture edges look sheared rather than crisp prisms
    let mut back_ring: Vec<(f32, f32)> = Vec::with_capacity(ring.len());
    for (k, q) in ring.iter().enumerate() {
        let (dx, dy) = (mid.0 - q.0, mid.1 - q.1);
        let dist = (dx * dx + dy * dy).sqrt();
        if dist > 0.5 {
            let inset = (0.5 + 2.0 * hash2(c.key.2 * 31 + k as i32, c.key.3 * 17 + side, 96) as f32).min(dist * 0.2);
            back_ring.push((q.0 + dx / dist * inset, q.1 + dy / dist * inset));
        } else {
            back_ring.push(*q);
        }
    }
    for k in 2..ring.len() {
        c.soup.tri(p(back_ring[0], deep), p(back_ring[k - 1], deep), p(back_ring[k], deep), n * -1.0, back);
    }
    for k in 0..ring.len() {
        let k2 = (k + 1) % ring.len();
        let (a, b) = (ring[k], ring[k2]);
        let (ba, bb) = (back_ring[k], back_ring[k2]);
        let edge = (p(a, 0.0) + p(b, 0.0)) * 0.5 - p(mid, 0.0);
        c.soup.quad(p(a, 0.0), p(b, 0.0), p(bb, deep), p(ba, deep), edge, rim);
    }
}

// A panel of the roof: rafters' colour underneath, edges all round, and a rafter that sticks out past it.
fn thicken_roof(s: &HouseSpec, c: &mut Cell) {
    let rafter = look(128, 98, 68, MAT_WOOD);
    let n = c.soup.look.len();
    let mut under = false;
    let mut top: Vec<Vec3> = Vec::new();
    for t in 0..n {
        let p = [c.soup.pts[t * 3], c.soup.pts[t * 3 + 1], c.soup.pts[t * 3 + 2]];
        // (in this frame the normal of a face that looks up points down)
        let ny = (p[1] - p[0]).cross(p[2] - p[0]).normalized().y;
        if ny > 0.5 {
            under = true;
            c.soup.look[t] = rafter;
        }
        let tiles = (c.soup.look[t].mat & 31) == MAT_SHINGLE || (c.soup.look[t].mat & 31) == MAT_TILE;
        if ny < -0.5 && tiles {
            for k in 0..3 {
                top.push(p[k]);
            }
        }
    }
    if top.len() < 3 {
        return;
    }
    c.shell = n;
    let down = Vec3::new(0.0, -ROOF_T, 0.0);
    if !under {
        for t in 0..(top.len() / 3) {
            c.soup.tri(top[t * 3] + down, top[t * 3 + 1] + down, top[t * 3 + 2] + down, Vec3::new(0.0, -1.0, 0.0), rafter);
        }
    }
    let mut plan: Vec<(f32, f32)> = Vec::new();
    for p in top.iter() {
        plan.push((p.x, p.z));
    }
    let ring = hull(&plan);
    if ring.len() < 3 {
        return;
    }
    let height = |q: (f32, f32)| {
        let mut h = 0.0;
        let mut best = f32::MAX;
        for p in top.iter() {
            let d = (p.x - q.0).abs() + (p.z - q.1).abs();
            if d < best {
                best = d;
                h = p.y;
            }
        }
        h
    };
    let mut mid = (0.0, 0.0);
    for q in ring.iter() {
        mid = (mid.0 + q.0 / (ring.len() as f32), mid.1 + q.1 / (ring.len() as f32));
    }
    // (broken edges are grey and dull: with the colour of boards the panels read as a stack of timber)
    let edge = look(112, 110, 106, MAT_CONCRETE);
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        let pa = Vec3::new(a.0, height(a), a.1);
        let pb = Vec3::new(b.0, height(b), b.1);
        let out = Vec3::new((a.0 + b.0) * 0.5 - mid.0, 0.0, (a.1 + b.1) * 0.5 - mid.1);
        c.soup.quad(pa, pb, pb + down, pa + down, out, edge);
    }
    if s.pitched && c.key.3 == 0 && (c.key.2 + c.key.4) % 2 == 0 {
        // down the slope, under the middle of the panel
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for p in top.iter() {
            let x = if s.ridge_lat { p.z } else { p.x };
            lo = lo.min(x);
            hi = hi.max(x);
        }
        let other = if s.ridge_lat { mid.0 } else { mid.1 };
        let at = |x: f32| {
            let q = if s.ridge_lat { (other, x) } else { (x, other) };
            Vec3::new(q.0, height(q) - ROOF_T, q.1)
        };
        let (a, b) = (at(lo), at(hi));
        let run = (b - a).normalized();
        let (a, b) = (a - run * 4.0, b + run * 13.0);
        let side = if s.ridge_lat { Vec3::new(3.0, 0.0, 0.0) } else { Vec3::new(0.0, 0.0, 3.0) };
        let low = Vec3::new(0.0, -6.0, 0.0);
        c.soup.solid(&[a - side + low, a + side + low, b + side + low, b - side + low, a - side, a + side, b + side, b - side], rafter, rafter);
    }
}

// The floors between the storeys and under the roof, and some of the walls inside: what the heap is made of beside the outer walls.
fn within(r: &Ruin, cells: &mut Cells) {
    let s = &r.spec;
    let storey = sites::storey(s.civic);
    let top = s.top() - s.base;
    let (w, d) = (s.w, s.d);
    let boards = if r.stuff == breaking::CONCRETE { look(150, 148, 142, MAT_CONCRETE) } else { look(150, 116, 80, MAT_WOOD) };
    let ceiling = look(198, 193, 180, MAT_PLASTER);
    let nx = (((w - 28.0) / FLOOR_PANEL) + 0.5).floor().max(1.0) as i32;
    let nz = (((d - 28.0) / FLOOR_PANEL) + 0.5).floor().max(1.0) as i32;
    let mut k = 1;
    while k <= s.storeys {
        let h = if k < s.storeys { s.level(k) - s.base + GROUND_UP } else { top };
        k += 1;
        if h > top + 1.0 || (k > s.storeys && !s.pitched) {
            continue;
        }
        let h = (h.min(top - 1.0)) as f32;
        for i in 0..nx {
            for j in 0..nz {
                // the cells' corners are drawn a little aside, so that no panel is square
                let x = |i: i32, j: i32| (-0.5 * w + 14.0 + (w - 28.0) * (i as f64) / (nx as f64) + if i > 0 && i < nx { 16.0 * (r.draw(k * 97 + i * 13 + j, 30) - 0.5) } else { 0.0 }) as f32;
                let z = |i: i32, j: i32| (-0.5 * d + 14.0 + (d - 28.0) * (j as f64) / (nz as f64) + if j > 0 && j < nz { 16.0 * (r.draw(k * 89 + i * 7 + j, 31) - 0.5) } else { 0.0 }) as f32;
                let at = |i: i32, j: i32| Vec3::new(x(i, j), h, z(i, j));
                let c = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                // broken across, and here and there a half of it gone to splinters
                let one = c[0] + (c[1] - c[0]) * (0.25 + 0.5 * r.draw(k * 83 + i * 11 + j, 42) as f32);
                let two = c[3] + (c[2] - c[3]) * (0.25 + 0.5 * r.draw(k * 79 + i * 17 + j, 43) as f32);
                for half in 0..2 {
                    if r.draw(k * 73 + i * 19 + j * 2 + half, 44) < 0.22 {
                        continue;
                    }
                    let q = if half == 0 { [c[0], one, two, c[3]] } else { [one, c[1], c[2], two] };
                    let down = Vec3::new(0.0, -7.0, 0.0);
                    let n = cell(cells, (FLOOR, k, i, half, j));
                    cells.list[n].soup.solid(&[q[0] + down, q[1] + down, q[2] + down, q[3] + down, q[0], q[1], q[2], q[3]], ceiling, boards);
                }
            }
        }
    }
    let plaster = look(196, 186, 166, MAT_PLASTER);
    let mut floor = 0;
    while floor < s.storeys {
        let h0 = s.level(floor) - s.base + GROUND_UP;
        let h1 = (h0 + storey - GROUND_UP).min(top - 10.0);
        floor += 1;
        for way in 0..2 {
            let len = if way == 0 { d } else { w } - 28.0;
            let across = if way == 0 { w } else { d };
            let at = (r.draw(floor * 5 + way, 32) - 0.5) * across * 0.35;
            let n = (len / 62.0).floor().max(1.0) as i32;
            for i in 0..n {
                for j in 0..2 {
                    if r.draw(floor * 211 + way * 101 + i * 2 + j, 33) > if way == 0 { 0.6 } else { 0.4 } {
                        continue;
                    }
                    let lo = -0.5 * len + len * (i as f64) / (n as f64);
                    let hi = lo + len / (n as f64);
                    let (y0, y1) = (h0 + (h1 - h0) * 0.5 * (j as f64), h0 + (h1 - h0) * 0.5 * ((j + 1) as f64));
                    let (a, b) = if way == 0 {
                        (Vec3::new((at - 3.0) as f32, y0 as f32, lo as f32), Vec3::new((at + 3.0) as f32, y1 as f32, hi as f32))
                    } else {
                        (Vec3::new(lo as f32, y0 as f32, (at - 3.0) as f32), Vec3::new(hi as f32, y1 as f32, (at + 3.0) as f32))
                    };
                    let c = cell(cells, (INNER, way, floor, i, j));
                    cells.list[c].soup.block(a, b, plaster, look(178, 140, 100, MAT_WOOD));
                }
            }
        }
    }
}

// Beams and boards that will stick out of the heap: joists under the floors till then.
fn joists(r: &Ruin, cells: &mut Cells) {
    let s = &r.spec;
    let top = (s.top() - s.base) as f32;
    let many = if r.stuff == breaking::SIDING { 16 } else if r.stuff == breaking::CONCRETE { 6 } else { 9 };
    let wood = look(166, 128, 86, MAT_WOOD);
    let end = look(204, 170, 118, MAT_WOOD);
    for k in 0..many {
        let long = (44.0 + 56.0 * r.draw(k, 34)) as f32;
        let along = r.draw(k, 35) < 0.5;
        let x = ((r.draw(k, 36) - 0.5) * (s.w - 30.0 - if along { long as f64 } else { 0.0 }).max(0.0)) as f32;
        let z = ((r.draw(k, 37) - 0.5) * (s.d - 30.0 - if along { 0.0 } else { long as f64 }).max(0.0)) as f32;
        let h = (GROUND_UP as f32) + (top - GROUND_UP as f32) * (0.3 + 0.65 * r.draw(k, 38) as f32);
        let board = k % 3 == 2;
        let (wide, thick) = if board { (11.0, 3.0) } else { (6.0, 7.0) };
        let half = if along { Vec3::new(0.5 * long, 0.5 * thick, 0.5 * wide) } else { Vec3::new(0.5 * wide, 0.5 * thick, 0.5 * long) };
        let c = cell(cells, (BEAM, k, 0, 0, 0));
        let mid = Vec3::new(x, h.min(top - 10.0), z);
        cells.list[c].soup.block(mid - half, mid + half, wood, end);
    }
}

// The side most of whose ground floor's wall is out; by the seed when none is.
fn weak_side(r: &Ruin) -> usize {
    let mut area = [0.0f64; 4];
    for c in r.holes.iter() {
        if c.floor == 0 && c.side >= 0 {
            area[c.side as usize % 4] += (c.hi - c.lo) * (c.z1 - c.z0);
        }
    }
    let mut best = (r.seed % 4) as usize;
    let mut most = 0.0;
    for k in 0..4 {
        if area[k] > most {
            most = area[k];
            best = k;
        }
    }
    best
}

// The turn that takes the way `from` to the way `to` (both of length 1).
fn swing(from: Vec3, to: Vec3) -> Quat {
    let axis = from.cross(to);
    let s = axis.length();
    let c = from.dot(to);
    if s < 0.001 {
        return if c > 0.0 { Quat::IDENTITY } else { Quat::from_axis_angle(if from.x.abs() < 0.9 { from.cross(Vec3::new(1.0, 0.0, 0.0)) } else { from.cross(Vec3::new(0.0, 0.0, 1.0)) }, 3.14159265) };
    }
    Quat::from_axis_angle(axis, atan2(s, c))
}

// What lies under a piece at (u, v): the heap, or the ground beside it, over the base.
fn under(r: &Ruin, ctx: &Ctx, u: f32, v: f32) -> f32 {
    let s = &r.spec;
    let (x, y) = to_world(s, s.shift + (u as f64), s.front_b - s.d * 0.5 + (v as f64));
    let heap = match r.top(x, y, 1.0) {
        Some(z) => z,
        None => -1.0e9,
    };
    // (inside the footprint the ground is the pad's, at the base)
    let inside = (u as f64).abs() < s.w * 0.5 && (v as f64).abs() < s.d * 0.5;
    let ground = if inside { s.base } else { ctx.ground(x, y) };
    (heap.max(ground) - s.base) as f32
}

// The same sampled once for the many corners; `under` is asked where it counts.
struct Floor {
    hu: f32, // half of what it covers
    hv: f32,
    heights: Vec<f32>,
    across: i32,
    along: i32,
}

const GRID: f32 = 24.0;

impl Floor {
    fn new(s: &HouseSpec) -> Floor {
        let (hu, hv) = (0.5 * s.w as f32 + 150.0, 0.5 * s.d as f32 + 150.0);
        Floor { hu: hu, hv: hv, heights: Vec::new(), across: (2.0 * hu / GRID) as i32 + 2, along: (2.0 * hv / GRID) as i32 + 2 }
    }

    // Samples `many` more of it. True: it is all there.
    fn fill(&mut self, r: &Ruin, ctx: &Ctx, many: usize) -> bool {
        let all = (self.across * self.along) as usize;
        let to = (self.heights.len() + many).min(all);
        for n in self.heights.len()..to {
            let (i, j) = (n as i32 % self.across, n as i32 / self.across);
            let h = under(r, ctx, -self.hu + GRID * (i as f32), -self.hv + GRID * (j as f32));
            self.heights.push(h);
        }
        to == all
    }

    fn at(&self, u: f32, v: f32) -> f32 {
        let x = ((u + self.hu) / GRID).max(0.0).min((self.across - 2) as f32);
        let y = ((v + self.hv) / GRID).max(0.0).min((self.along - 2) as f32);
        let (i, j) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - i as f32, y - j as f32);
        let h = |i: i32, j: i32| self.heights[(j * self.across + i) as usize];
        let low = h(i, j) + (h(i + 1, j) - h(i, j)) * fx;
        let high = h(i, j + 1) + (h(i + 1, j + 1) - h(i, j + 1)) * fx;
        low + (high - low) * fy
    }
}

// Where and how a piece lies.
fn lay(r: &Ruin, ctx: &Ctx, floor: &Floor, p: &mut Piece, stumps: &Vec<Gone>, weak: usize, leaners: &mut i32) {
    let s = &r.spec;
    let (hw, hd) = (0.5 * s.w as f32, 0.5 * s.d as f32);
    let n = p.id;
    let draw = |k: i32| r.draw(n, k) as f32;
    let top = (s.top() - s.base) as f32;
    let high = (p.c0.y / top.max(1.0)).max(0.0).min(1.3);
    let toward = outward(weak as i32);
    let mut to = Vec3::new(p.c0.x, 0.0, p.c0.z);
    // the face that will be up
    let mut face = Vec3::new(0.0, 1.0, 0.0);
    let mut lean: Option<usize> = None;
    let mut tilt = 0.55 * draw(1) * draw(2);
    let mut yaw = (draw(3) - 0.5) * 1.4;
    let mut embed; // how far into what is under it
    // Some(share): sunk until no more than this share of its height stands out of the rubble, 0: under it
    let mut out_of: Option<f32> = None;
    if p.kind == WALL {
        embed = 0.5 + 3.5 * draw(4); // the walls are what one sees
        face = outward(p.side);
        // out or in, the higher the farther
        let out = high * 80.0 * (draw(5) - 0.45) + (draw(6) - 0.6) * 40.0;
        let out = if draw(7) < 0.14 { 20.0 + 85.0 * draw(8) } else { out };
        let along = Vec3::new(face.z, 0.0, face.x);
        to = to + face * out + along * ((draw(9) - 0.5) * 60.0) + toward * (high * 25.0);
        if draw(15) < 0.3 {
            // one end of it up
            tilt = 0.5 + 0.45 * draw(1);
            embed = 4.0 + 8.0 * draw(4);
        }
        if p.ground && *leaners > 0 && draw(10) < 0.4 {
            // against a stub of its own wall
            for k in 0..stumps.len() {
                let g = &stumps[(k + n as usize) % stumps.len()];
                if g.side == p.side && g.h1 > UP + 22.0 && g.t1 - g.t0 > 12.0 {
                    lean = Some((k + n as usize) % stumps.len());
                    *leaners -= 1;
                    break;
                }
            }
        }
    } else if p.kind == ROOF {
        to = to * (0.7 + 0.25 * draw(5)) + Vec3::new((draw(6) - 0.5) * 70.0, 0.0, (draw(7) - 0.5) * 70.0) + toward * 55.0;
        tilt = 0.45 * draw(1);
        yaw = (draw(3) - 0.5) * 1.6;
        embed = 2.0 + 4.0 * draw(4);
        // much of the roof is gone under what came down on it, and much of the rest sticks out of the heap aslant
        if draw(15) < 0.64 {
            out_of = Some(0.0);
        } else if draw(15) < 0.9 {
            tilt = 0.3 + 0.55 * draw(1);
            out_of = Some(0.35 + 0.3 * draw(16));
        }
    } else if p.kind == BEAM {
        to = to * 1.05 + Vec3::new((draw(6) - 0.5) * 120.0, 0.0, (draw(7) - 0.5) * 120.0);
        yaw = draw(3) * 6.2831853;
        tilt = 0.25 + 0.55 * draw(1);
        embed = 3.0 + 12.0 * draw(4);
    } else if p.kind == CHIMNEY {
        to = to + toward * (40.0 + 50.0 * draw(5)) + Vec3::new((draw(6) - 0.5) * 60.0, 0.0, (draw(7) - 0.5) * 60.0);
        face = Vec3::new(draw(8) - 0.5, 0.2, draw(9) - 0.5).normalized();
        embed = 6.0 + 8.0 * draw(4);
    } else {
        // floors and the walls inside, under the rest
        to = to + Vec3::new((draw(6) - 0.5) * 80.0, 0.0, (draw(7) - 0.5) * 80.0) + toward * (20.0 * high);
        embed = 3.0 + 8.0 * draw(4);
        if p.kind == FLOOR {
            // the floors are under it all but for a corner here and there
            tilt = 0.3 + 0.5 * draw(1);
            out_of = Some(if draw(15) < 0.7 { 0.0 } else { 0.3 + 0.25 * draw(16) });
        }
        if p.kind == INNER {
            face = if p.side == 0 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 0.0, 1.0) };
        } else if p.kind == OTHER {
            face = Vec3::new(draw(8) - 0.5, 0.6, draw(9) - 0.5).normalized();
        }
    }
    // (more walls than not lie with their outer face up: that is what tells one they were walls)
    let down = (p.kind == WALL && draw(11) < 0.22) || (p.kind == INNER && draw(11) < 0.5);
    let up = Vec3::new(0.0, if down { -1.0 } else { 1.0 }, 0.0);
    if p.kind == ROOF {
        // its own slope: the mean way its tiles look
        let mut m = Vec3::ZERO;
        for t in 0..p.soup.look.len() {
            let l = p.soup.look[t];
            if (l.mat & 31) == MAT_SHINGLE || (l.mat & 31) == MAT_TILE {
                let (a, b, c) = (p.soup.pts[t * 3], p.soup.pts[t * 3 + 1], p.soup.pts[t * 3 + 2]);
                let v = (b - a).cross(c - a);
                if v.y < 0.0 {
                    m = m - v;
                }
            }
        }
        face = if m.length() > 0.001 { m.normalized() } else { Vec3::new(0.0, 1.0, 0.0) };
    }
    let lie = if p.kind == BEAM { Quat::IDENTITY } else { swing(face, up) };
    let spin = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), yaw);
    let about = draw(12) * 6.2831853;
    let mut turn = spin.mul(lie);
    // lies as the heap under it does
    let (fu, fv) = (to.x.max(-hw - 100.0).min(hw + 100.0), to.z.max(-hd - 100.0).min(hd + 100.0));
    let slope_u = (floor.at(fu + 20.0, fv) - floor.at(fu - 20.0, fv)) / 40.0;
    let slope_v = (floor.at(fu, fv + 20.0) - floor.at(fu, fv - 20.0)) / 40.0;
    turn = swing(Vec3::new(0.0, 1.0, 0.0), Vec3::new(-slope_u, 1.0, -slope_v).normalized()).mul(turn);
    let tip = Quat::from_axis_angle(Vec3::new(cos(about), 0.0, sin(about)), tilt);
    turn = tip.mul(turn);
    if let Some(k) = lean {
        // upright, its top gone over onto the stub
        let g = &stumps[k];
        let normal = outward(p.side);
        let from = if draw(13) < 0.5 { 1.0 } else { -1.0 };
        let axis = Vec3::new(0.0, 1.0, 0.0).cross(normal * -from);
        turn = Quat::from_axis_angle(axis, 0.75 + 0.35 * draw(14));
        let t = 0.5 * (g.t0 + g.t1);
        let at = on_wall(2.0 * hw, 2.0 * hd, p.side, t, 0.0, if from > 0.0 { -18.0 } else { OUTER_T as f32 + 18.0 });
        to = Vec3::new(at.x, 0.0, at.z);
        embed = 3.0;
    }
    // not farther than 126 from the walls
    let mut w: Vec<Vec3> = Vec::new();
    let (mut least, mut most) = (Vec3::ZERO, Vec3::ZERO);
    for q in p.soup.pts.iter() {
        let v = turn.rotate(*q);
        least = Vec3::new(least.x.min(v.x), 0.0, least.z.min(v.z));
        most = Vec3::new(most.x.max(v.x), 0.0, most.z.max(v.z));
        w.push(v);
    }
    let (ru, rv) = (hw + 126.0, hd + 126.0);
    to.x = to.x.max(-ru - least.x).min(ru - most.x);
    to.z = to.z.max(-rv - least.z).min(rv - most.z);
    // sunk into what is under it
    let mut lowest = 0;
    for k in 1..w.len() {
        if w[k].y < w[lowest].y {
            lowest = k;
        }
    }
    let (mut gap, mut over) = (f32::MAX, f32::MIN);
    for k in 0..w.len() {
        let q = w[k];
        let d = q.y - floor.at(to.x + q.x, to.z + q.z);
        gap = gap.min(d);
        over = over.max(d);
    }
    let under_low = under(r, ctx, to.x + w[lowest].x, to.z + w[lowest].z);
    let sunk = match out_of {
        Some(share) => share * (over - gap) - over - 1.0,
        None => -gap - embed,
    };
    let mut h = sunk.min(under_low - w[lowest].y - 1.0);
    let top_rel = h + over;
    if top_rel > 38.0 {
        h -= top_rel - 38.0;
    }
    p.lost = out_of.map_or(false, |share| share <= 0.0);
    p.rest = Vec3::new(to.x, h, to.z);
    p.turn = turn;
    (p.full, p.off) = sample(r, p.rest.x as f64, p.rest.z as f64);
}

// Small stuff on the heap: bricks, splinters and shingles, a curtain, a pan or two.
fn small_stuff(r: &Ruin, pal: &Pal, ctx: &Ctx, out: &mut Soup) {
    let s = &r.spec;
    let (hw, hd) = (0.5 * s.w, 0.5 * s.d);
    let many = ((s.w * s.d) / 1800.0).floor().max(100.0).min(170.0) as i32;
    let roof = Look { col: pal.roofs[s.ri], mat: 0 };
    for k in 0..many {
        let draw = |n: i32| r.draw(k, 60 + n);
        let u = ((draw(0) - 0.5) * (2.0 * hw + 90.0)) as f32;
        let v = ((draw(1) - 0.5) * (2.0 * hd + 90.0)) as f32;
        let at = Vec3::new(u, under(r, ctx, u, v) + 1.5, v);
        let turn = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), 6.2831853 * draw(2) as f32).mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), (draw(3) - 0.5) as f32 * 0.7));
        let what = draw(4);
        let (size, l) = if what < 0.4 {
            if r.stuff == breaking::SIDING {
                (Vec3::new(7.0 + 6.0 * draw(5) as f32, 0.8, 1.3), look(192, 156, 108, MAT_WOOD))
            } else if r.stuff == breaking::BRICK {
                (Vec3::new(4.0, 1.8, 2.0), if draw(6) < 0.3 { look(136, 90, 76, 0) } else { look(166, 112, 92, 0) })
            } else {
                (Vec3::new(2.0 + 4.0 * draw(5) as f32, 1.5, 2.0 + 3.0 * draw(6) as f32), look(212, 206, 194, MAT_PLASTER))
            }
        } else if what < 0.68 {
            (Vec3::new(4.5, 0.8, 3.5), roof)
        } else {
            (Vec3::new(5.0 + 9.0 * draw(5) as f32, 1.2, 1.5), look(128, 100, 72, MAT_WOOD))
        };
        let mut c = [Vec3::ZERO; 8];
        if what < 0.4 && r.stuff != breaking::SIDING {
            // irregular 4-triangle tetrahedron for brick, plaster and concrete chunks (3x fewer tris than a box)
            let mut v = [Vec3::ZERO; 4];
            let offsets = [(-1.0, -0.8, -0.6), (1.0, -0.6, -0.7), (0.1, -0.7, 1.0), (-0.2, 1.0, 0.1)];
            for m in 0..4 {
                let jitter = (0.7 + 0.6 * draw(7 + m as i32)) as f32;
                let local = Vec3::new(offsets[m].0 * size.x * jitter, offsets[m].1 * size.y * jitter, offsets[m].2 * size.z * jitter);
                v[m] = turn.rotate(local) + at;
            }
            let mid = (v[0] + v[1] + v[2] + v[3]) * 0.25;
            for f in [(0, 1, 2), (0, 1, 3), (0, 2, 3), (1, 2, 3)] {
                let fc = (v[f.0] + v[f.1] + v[f.2]) * (1.0 / 3.0);
                out.tri(v[f.0], v[f.1], v[f.2], fc - mid, l);
            }
        } else {
            let taper = if r.stuff == breaking::SIDING && what < 0.4 { 0.55 } else { 1.0 };
            for m in 0..8 {
                let end = if m % 4 == 1 || m % 4 == 2 { taper } else { 1.0 };
                let x = if m % 4 == 1 || m % 4 == 2 { size.x } else { -size.x };
                let y = if m >= 4 { size.y } else { -size.y };
                let z = (if m % 4 >= 2 { size.z } else { -size.z }) * end;
                c[m] = turn.rotate(Vec3::new(x, y, z)) + at;
            }
            out.solid(&c, l, l);
        }
    }
    // a curtain or a cloth, crumpled
    let cloth = [look(146, 60, 58, 0), look(70, 96, 128, 0), look(190, 170, 120, 0)];
    for k in 0..2 {
        let draw = |n: i32| r.draw(300 + k, 60 + n);
        let u = ((draw(0) - 0.5) * s.w * 0.8) as f32;
        let v = ((draw(1) - 0.5) * s.d * 0.8) as f32;
        let turn = 6.2831853 * draw(2) as f32;
        let (cu, su) = (cos(turn), sin(turn));
        let l = cloth[((draw(3) * 3.0) as usize).min(2)];
        let mut prev = [Vec3::ZERO; 2];
        for i in 0..5 {
            let x = -18.0 + 9.0 * (i as f32);
            let mut now = [Vec3::ZERO; 2];
            for j in 0..2 {
                let z = if j == 0 { -9.0 } else { 9.0 + 3.0 * ((i % 3) as f32) };
                let (a, b) = (u + cu * x - su * z, v + su * x + cu * z);
                now[j] = Vec3::new(a, under(r, ctx, a, b) + 2.0 + 3.0 * ((i + j) % 2) as f32, b);
            }
            if i > 0 {
                out.quad(prev[0], now[0], now[1], prev[1], Vec3::new(0.0, 1.0, 0.0), l);
            }
            prev = now;
        }
    }
    let iron = look(46, 46, 50, 0);
    for k in 0..2 {
        let draw = |n: i32| r.draw(400 + k, 60 + n);
        let u = ((draw(0) - 0.5) * s.w * 0.9) as f32;
        let v = ((draw(1) - 0.5) * s.d * 0.9) as f32;
        let h = under(r, ctx, u, v);
        out.block(Vec3::new(u - 5.0, h, v - 5.0), Vec3::new(u + 5.0, h + 4.0, v + 5.0), iron, look(70, 70, 76, 0));
        out.block(Vec3::new(u + 5.0, h + 2.5, v - 1.0), Vec3::new(u + 15.0, h + 4.0, v + 1.0), iron, iron);
    }
}

// The cutting and laying in hand. It is done a slice at a time while the house cracks, each slice well under 2 ms.
struct Job {
    stage: u8,
    at: usize,    // how far the stage has got
    scale: usize, // a slice does this many times its share
    drawn: Batch, // the house as the renderer is given it
    house: Soup,  // and in its own frame
    gone: Vec<Gone>, // the stubs, and behind them what was broken out before
    stubs: usize,    // how many of those are stubs
    grid: Grid,
    cells: Cells,
    loose: Soup, // what is no face of a wall or the roof
    bunch: Vec<usize>,
    around: Vec<(Vec3, Vec3)>,
    chimneys: Vec<(Vec3, Vec3, Look)>,
    floor: Floor,
    leaners: i32, // so many more pieces may lean on a stub
}

// The stages, in their order, and how much of each a slice does.
const DRAW: u8 = 0;
const TURN: u8 = 1; // triangles:
const TURNS: usize = 4000;
const FACES: u8 = 2;
const FACES_DONE: usize = 1000;
const BUNCH: u8 = 3;
const LOOSE: u8 = 4;
const LOOSE_DONE: usize = 1500;
const THICKEN: u8 = 5; // cells:
const THICKENED: usize = 150;
const PIECES: u8 = 6;
const SAMPLE: u8 = 7; // samples of the floor:
const SAMPLES: usize = 600;
const LAY: u8 = 8; // pieces:
const LAID: usize = 150;
const REST: u8 = 9;
const MOUND: u8 = 10;

impl Job {
    fn next(&mut self) {
        self.stage += 1;
        self.at = 0;
    }

    // Goes on by `many` of `all`; true at the end, where the next stage begins.
    fn on(&mut self, many: usize, all: usize) -> (usize, usize, bool) {
        let (from, to) = (self.at, (self.at + many * self.scale).min(all));
        self.at = to;
        let done = to == all;
        if done {
            self.next();
        }
        (from, to, done)
    }
}

// The house of `r` before anything is done to it: `step` does the work, a slice at a time.
pub fn begin(r: &Ruin) -> Broken {
    let s = &r.spec;
    let fm = s.front_b - s.d * 0.5;
    let mut gone = stumps(r);
    let stubs = gone.len();
    for c in r.holes.iter() {
        if c.side < 0 {
            continue;
        }
        let off = if c.along_i { s.shift } else { fm };
        let h1 = (c.z1 - s.base) as f32;
        gone.push(Gone { side: c.side % 4, t0: (c.lo - off) as f32, t1: (c.hi - off) as f32, h0: (c.z0 - s.base) as f32, h1: h1, h1_end: h1, hole: true });
    }
    let job = Job { stage: DRAW, at: 0, scale: 1, drawn: Batch::new(), house: Soup::new(), gone: gone, stubs: stubs, grid: Grid::new(s), cells: Cells { list: Vec::new(), index: Vec::new() }, loose: Soup::new(), bunch: Vec::new(), around: Vec::new(), chimneys: Vec::new(), floor: Floor::new(s), leaners: 8 };
    Broken { pieces: Vec::new(), stubs: Soup::new(), stay: Soup::new(), inside: Soup::new(), litter: Soup::new(), weak: weak_side(r), holes: r.holes.len(), open: false, baked: false, mound: None, job: Some(job) }
}

// The house of `r` taken to pieces, all at once.
pub fn break_up(world: &mut World, r: &Ruin) -> Broken {
    let mut b = begin(r);
    b.finish(world, r);
    b
}

// For a house that only cracks yet, so that the work is done before it gives way: it is begun, and `step` goes on with it, with the heap that is
// answered here. None: it never gives way.
pub fn break_ahead(world: &mut World, s: &HouseSpec) -> Option<(Ruin, Broken)> {
    let stuff = stuff_of(s)?;
    let r = world.ruin_of(s, stuff);
    let b = begin(&r);
    Some((r, b))
}

// Pieces from the cells, in the order of their keys, and when each gives way: at the weak side first, away from there later.
fn pieces_of(r: &Ruin, mut cells: Vec<Cell>, weak: usize) -> Vec<Piece> {
    let s = &r.spec;
    cells.sort_by(|a, b| a.key.cmp(&b.key));
    let edge = outward(weak as i32);
    let from = Vec3::new(edge.x * 0.5 * s.w as f32, 0.0, edge.z * 0.5 * s.d as f32);
    let far = (s.w * s.w + s.d * s.d).sqrt() as f32;
    let mut pieces: Vec<Piece> = Vec::new();
    for c in cells {
        if c.soup.look.is_empty() {
            continue;
        }
        let (mut lo, mut hi) = (c.soup.pts[0], c.soup.pts[0]);
        for p in c.soup.pts.iter() {
            lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        let mid = (lo + hi) * 0.5;
        // (the floors, inner walls and joists made here are hidden until they move)
        let shell = if c.key.0 >= FLOOR { 0 } else if c.shell > 0 { c.shell } else { c.soup.look.len() };
        let mut soup = c.soup;
        for i in 0..soup.pts.len() {
            soup.pts[i] = soup.pts[i] - mid;
        }
        let k = c.key;
        let ground = (k.0 == WALL || k.0 == INNER) && lo.y < UP + 0.6 * sites::storey(s.civic) as f32;
        let id = (((k.0 as i32 * 16 + k.1 + 1) * 128 + k.2 + 32) * 128 + k.3 + 32) * 128 + k.4 + 32;
        let (du, dv) = (mid.x - from.x, mid.z - from.z);
        let dist = (du * du + dv * dv).sqrt();
        let mut after = 0.02 + 0.26 * (dist / far).min(1.0) + 0.03 * r.draw(id, 40) as f32;
        if k.0 == CHIMNEY {
            after += 0.1;
        } else if k.0 == ROOF {
            after += 0.13 * r.draw(id, 41) as f32 + if (if s.ridge_lat { mid.z.abs() } else { mid.x.abs() }) < 60.0 { 0.05 } else { 0.0 };
        }
        pieces.push(Piece { soup: soup, full: 0.0, off: 0.0, shell: shell, c0: mid, rest: mid, turn: Quat::IDENTITY, low: lo.y - mid.y, after: after, faster: 1.0, ground: ground, kind: k.0, side: k.1, id: id, lost: false });
    }
    pieces
}

fn smooth(t: f32) -> f32 {
    let t = t.max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Broken {
    // Is the work done, so that it can be drawn?
    pub fn laid(&self) -> bool {
        self.job.is_none()
    }

    // Is it still the house as it stands: with no more broken out of it, and open or closed as it was when it was cut?
    pub fn fits(&self, world: &World, s: &HouseSpec) -> bool {
        let holes = world.doors.holes_for(s.lcx, s.lcy).iter().filter(|&&(_k, idx)| world.doors.holes[idx].left <= 0.0).count();
        holes == self.holes && (self.job.as_ref().map_or(false, |j| j.stage == DRAW) || is_open(world, s) == self.open)
    }

    // What is left of the work, all of it now.
    pub fn finish(&mut self, world: &mut World, r: &Ruin) {
        if let Some(j) = self.job.as_mut() {
            j.scale = 1000;
        }
        while !self.step(world, r) {}
    }

    // One slice of the work that is left, of the house of the heap `r`. True: it is all done.
    pub fn step(&mut self, world: &mut World, r: &Ruin) -> bool {
        let mut j = match self.job.take() {
            Some(j) => j,
            None => return true,
        };
        let s = &r.spec;
        match j.stage {
            DRAW => {
                self.open = is_open(world, s);
                j.drawn = ghost(world, r);
                j.next();
            }
            TURN => {
                let (from, to, done) = j.on(TURNS, j.drawn.triangle_count());
                turn_in(r, &j.drawn, from, to, &mut j.house, &mut self.inside);
                if done {
                    j.drawn = Batch::new();
                }
            }
            FACES => {
                let (from, to, done) = j.on(FACES_DONE, j.house.look.len());
                sort_faces(&j.grid, &j.house, from, to, &j.gone, &mut j.cells, &mut self.stay, &mut j.loose);
                if done {
                    j.house = Soup::new();
                }
            }
            BUNCH => {
                j.bunch = bunches(&j.loose);
                j.around = boxes(&j.loose, &j.bunch);
                j.next();
            }
            LOOSE => {
                let (from, to, _done) = j.on(LOOSE_DONE, j.loose.look.len());
                sort_loose(&j.grid, &j.loose, &j.bunch, &j.around, from, to, &j.gone, &mut j.cells, &mut j.chimneys);
            }
            THICKEN => {
                let wall = civic::wall_colour(&world.pal, s);
                let (from, to, _done) = j.on(THICKENED, j.cells.list.len());
                for n in from..to {
                    if j.cells.list[n].key.0 == WALL {
                        thicken_wall(&j.grid, &mut j.cells.list[n], r.stuff, wall);
                    } else if j.cells.list[n].key.0 == ROOF {
                        thicken_roof(s, &mut j.cells.list[n]);
                    }
                }
            }
            PIECES => {
                // the chimney comes apart into blocks
                for k in 0..j.chimneys.len() {
                    let (lo, hi, l) = j.chimneys[k];
                    let parts = (((hi.y - lo.y) / 34.0).round() as i32).max(1);
                    for i in 0..parts {
                        let a = lo.y + (hi.y - lo.y) * (i as f32) / (parts as f32);
                        let b = lo.y + (hi.y - lo.y) * ((i + 1) as f32) / (parts as f32);
                        let n = cell(&mut j.cells, (CHIMNEY, k as i32, i, 0, 0));
                        j.cells.list[n].soup.block(Vec3::new(lo.x, a, lo.z), Vec3::new(hi.x, b, hi.z), l, l);
                    }
                }
                within(r, &mut j.cells);
                joists(r, &mut j.cells);
                let cells = std::mem::replace(&mut j.cells.list, Vec::new());
                self.pieces = pieces_of(r, cells, self.weak);
                j.gone.truncate(j.stubs); // the stubs alone from here
                j.next();
            }
            SAMPLE => {
                let ctx = Ctx::new(&world.seed, &mut world.cache, r.own.0, r.own.1);
                if j.floor.fill(r, &ctx, SAMPLES * j.scale) {
                    j.next();
                }
            }
            LAY => {
                let ctx = Ctx::new(&world.seed, &mut world.cache, r.own.0, r.own.1);
                let (from, to, _done) = j.on(LAID, self.pieces.len());
                for n in from..to {
                    lay(r, &ctx, &j.floor, &mut self.pieces[n], &j.gone, self.weak, &mut j.leaners);
                }
            }
            REST => {
                let ctx = Ctx::new(&world.seed, &mut world.cache, r.own.0, r.own.1);
                let takes = collapse::TAKES as f32;
                for p in self.pieces.iter_mut() {
                    let time = takes - 0.12 - p.after;
                    let need = p.c0.y - p.rest.y + 20.0;
                    p.faster = (need / (163.5 * time * time)).max(1.0);
                }
                standing(r, &world.pal, &mut self.stubs);
                small_stuff(r, &world.pal, &ctx, &mut self.litter);
                if r.burnt > 0.0 {
                    let burnt = r.burnt as f32;
                    let salt = r.spec.lcx + r.spec.lcy;
                    let bake_soup = |s: &mut Soup| {
                        let s0 = if s.pts.is_empty() { 0.0 } else { s.pts[0].x as f64 };
                        for t in 0..s.look.len() {
                            if burnt > 0.5 {
                                s.look[t].mat &= !MAT_LIT;
                            }
                            s.look[t].col = charred(s.look[t].col, s.look[t].mat, burnt, t, salt + s0);
                        }
                    };
                    bake_soup(&mut self.stubs);
                    bake_soup(&mut self.stay);
                    bake_soup(&mut self.litter);
                    for p in self.pieces.iter_mut() {
                        bake_soup(&mut p.soup);
                    }
                    self.baked = true;
                }
                j.next();
            }
            _ => {
                self.mound = Some(Mound::new(r, &world.pal, STEP));
            }
        }
        if j.stage == MOUND && self.mound.is_some() {
            return true;
        }
        self.job = Some(j);
        false
    }

    pub fn pieces(&self) -> usize {
        self.pieces.len()
    }

    pub fn triangles(&self) -> usize {
        let mut n = self.stubs.look.len() + self.stay.look.len();
        for p in self.pieces.iter() {
            n += p.soup.look.len();
        }
        n
    }

    // Where piece `p` is, how it is turned, and how far it has got from standing to lying.
    fn pose(&self, r: &Ruin, p: &Piece, heaped: f64) -> (Vec3, Quat, f32) {
        let age = r.age as f32;
        // the heap comes up under what is to lie on it
        let ride = if heaped >= 1.0 { 0.0 } else { p.full.max(UP) - (p.full * heaped as f32).max(UP) };
        let to = p.rest - Vec3::new(0.0, ride, 0.0);
        let t = age - p.after;
        if p.ground {
            // over about its foot
            let q = smooth(t / 0.55);
            let q = if t >= 0.75 { 1.0 } else { q * q };
            let turn = Quat::IDENTITY.slerp(p.turn, q);
            let foot = Vec3::new(p.c0.x, p.c0.y + p.low, p.c0.z);
            let about = foot + turn.rotate(p.c0 - foot);
            let k = q * q;
            return (about + (to - about) * k, turn, q);
        }
        // what is above comes down on it as one, leaning to where it gave way, and comes apart on the way
        let way = outward(self.weak as i32);
        let lean = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0).cross(way), 0.09 * smooth(age / 0.7));
        let s = &r.spec;
        let pivot = Vec3::new(way.x * 0.5 * s.w as f32, UP + 90.0, way.z * 0.5 * s.d as f32);
        let start = if p.c0.y > UP + 60.0 { pivot + lean.rotate(p.c0 - pivot) } else { p.c0 };
        let need = p.c0.y - to.y;
        let fallen = r.sunk(p.after as f64) as f32 * p.faster;
        let (mut h, q, mut hop, mut rock) = if need > 25.0 {
            let free = start.y - fallen;
            let (h, q) = if free > to.y {
                (free, ((p.c0.y - free) / need).max(0.0).min(1.0))
            } else {
                (to.y, 1.0)
            };
            let mut hop = 0.0f32;
            let mut rock = 0.0f32;
            if free <= to.y && age < collapse::TAKES as f32 {
                let t_hit = p.after + (2.0 * (start.y - to.y).max(0.0) / (ruins::PULL as f32 * p.faster)).sqrt();
                let dt = age - t_hit;
                if dt > 0.0 && dt < 0.28 {
                    let s = dt / 0.28;
                    let env = (1.0 - s) * (1.0 - s);
                    let end_fade = 1.0 - smooth((age - (collapse::TAKES as f32 - 0.15)) / 0.15);
                    hop = env * (sin(s * 6.2831853)).abs() * 5.0 * end_fade;
                    rock = env * sin(s * 6.2831853) * 0.08 * end_fade;
                }
            }
            (h, q, hop, rock)
        } else {
            let q = smooth(t / 0.7);
            (start.y + (to.y - start.y) * q, q, 0.0, 0.0)
        };
        if age >= collapse::TAKES as f32 {
            hop = 0.0;
            rock = 0.0;
            h = to.y;
        }
        let q = if age >= collapse::TAKES as f32 { 1.0 } else { q };
        let k = q * q.sqrt();
        let mut turn = if start.y != p.c0.y { lean.slerp(p.turn, k) } else { Quat::IDENTITY.slerp(p.turn, k) };
        if rock != 0.0 {
            turn = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), rock).mul(turn);
        }
        (Vec3::new(start.x + (to.x - start.x) * k, h + hop, start.z + (to.z - start.z) * k), turn, q)
    }

    // What an open house had within, `down` under where it stood: drawn with the rest for the first INSIDE_SEEN seconds, until the walls are over it.
    pub fn within_of(&self, r: &Ruin, ox: f64, oy: f64, down: f32, out: &mut Batch) {
        Map::of(r, ox, oy).emit(out, &self.inside, self.inside.look.len(), Quat::IDENTITY, Vec3::new(0.0, -down, 0.0), true);
    }

    // All of it but that as it is `r.age` seconds after it gave way, about (ox, oy): as it stood at 0, as it lies from collapse::TAKES on.
    pub fn draw(&self, r: &Ruin, ox: f64, oy: f64, out: &mut Batch) {
        let mut scratch = Vec::new();
        self.draw_with(r, ox, oy, out, &mut scratch);
    }

    // Same as `draw`, reusing `scratch` to avoid allocating temporary mound vertices each frame.
    pub fn draw_with(&self, r: &Ruin, ox: f64, oy: f64, out: &mut Batch, scratch: &mut Vec<Vec3>) {
        let mut map = Map::of(r, ox, oy);
        let heaped = r.heaped();
        if let Some(m) = &self.mound {
            m.emit(&map, heaped, out, scratch);
        }
        if self.baked {
            map.burnt = 0.0;
        }
        map.emit(out, &self.stubs, self.stubs.look.len(), Quat::IDENTITY, Vec3::ZERO, true);
        map.emit(out, &self.stay, self.stay.look.len(), Quat::IDENTITY, Vec3::ZERO, true);
        for p in self.pieces.iter() {
            let (at, turn, q) = self.pose(r, p, heaped);
            if p.lost && q >= 1.0 {
                continue;
            }
            let many = if q < 0.02 { p.shell } else { p.soup.look.len() };
            map.emit(out, &p.soup, many, turn, at, q < 0.12);
        }
    }

    // The small stuff, for when one is near.
    pub fn small(&self, r: &Ruin, ox: f64, oy: f64, out: &mut Batch) {
        let mut map = Map::of(r, ox, oy);
        if self.baked {
            map.burnt = 0.0;
        }
        map.emit(out, &self.litter, self.litter.look.len(), Quat::IDENTITY, Vec3::ZERO, true);
    }

    // For the check (survivalcheck ruinlook): as it lies, how far the lowest corner of a piece is over what is under it (none should be), how far
    // any corner is from the footprint, and how far over what is under it.
    pub fn lies_how(&self, world: &mut World, r: &Ruin) -> (f32, f32, f32) {
        let s = &r.spec;
        let ctx = Ctx::new(&world.seed, &mut world.cache, r.own.0, r.own.1);
        let (mut hover, mut outside, mut over) = (f32::MIN, 0.0f32, f32::MIN);
        for p in self.pieces.iter() {
            let (mut low, mut held) = (f32::MAX, 0.0);
            for q in p.soup.pts.iter() {
                let v = p.turn.rotate(*q) + p.rest;
                let h = under(r, &ctx, v.x, v.z);
                if v.y < low {
                    low = v.y;
                    held = h;
                }
                over = over.max(v.y - h);
                let du = (v.x.abs() - 0.5 * s.w as f32).max(0.0);
                let dv = (v.z.abs() - 0.5 * s.d as f32).max(0.0);
                outside = outside.max((du * du + dv * dv).sqrt());
            }
            hover = hover.max(low - held);
        }
        (hover, outside, over)
    }
}

// What the heap is made of, by the walls: mostly of the first ones.
fn rubble(r: &Ruin, pal: &Pal) -> [Look; 8] {
    let s = &r.spec;
    let wall = civic::wall_colour(pal, s);
    let own = Look { col: wall, mat: town::wall_material(s) };
    let roof = Look { col: pal.roofs[s.ri], mat: MAT_DIRT };
    let grey = look(164, 158, 146, MAT_CONCRETE);
    let dust = look(122, 110, 96, MAT_DIRT);
    let timber = look(146, 112, 76, MAT_WOOD);
    let white = look(196, 190, 177, MAT_PLASTER);
    if r.stuff == breaking::SIDING {
        [look(172, 138, 96, MAT_WOOD), timber, white, own, grey, dust, look(112, 86, 60, MAT_WOOD), roof]
    } else if r.stuff == breaking::BRICK {
        [own, Look { col: wall.scaled(0.78), mat: MAT_BRICK }, own, grey, dust, white, timber, roof]
    } else if r.stuff == breaking::CONCRETE {
        [grey, look(140, 138, 132, MAT_CONCRETE), look(112, 110, 104, MAT_CONCRETE), dust, grey, timber, white, roof]
    } else {
        [white, grey, own, look(150, 90, 68, MAT_BRICK), dust, timber, look(214, 208, 196, MAT_PLASTER), roof]
    }
}

// What the heap's height at (u, v) is made of: all of it down (`full`), and how far under that for being outside the walls.
fn sample(r: &Ruin, u: f64, v: f64) -> (f32, f32) {
    let s = &r.spec;
    let (hw, hd) = (0.5 * s.w, 0.5 * s.d);
    let (du, dv) = ((u.abs() - hw).max(0.0), (v.abs() - hd).max(0.0));
    let off = ((du * du + dv * dv).sqrt() * ruins::SKIRT) as f32;
    let (x, y) = to_world(s, s.shift + u, s.front_b - hd + v);
    match r.top(x, y, 1.0) {
        Some(z) => ((z - s.base) as f32 + off, off),
        None => (NEVER, off),
    }
}

#[derive(Clone, Copy)]
struct Vert {
    u: f32,
    v: f32,
    full: f32,
    off: f32,
    add: f32,     // over the heap there
    skirt: bool,  // outside the walls
}

impl Vert {
    fn at(&self, heaped: f32) -> f32 {
        let h = (self.full * heaped).max(UP) - self.off;
        // (round the walls it is there only as far as it has grown; within them it begins just under the floor it takes over from)
        let h = if self.skirt { -30.0 + (h + 30.0) * (heaped * 4.0).min(1.0) } else { h - 1.5 * (1.0 - (heaped * 6.0).min(1.0)) };
        h + self.add * heaped
    }
}

// The heap: a surface sampled from Ruin::top, broken into patches of what the house was made of, with dark gaps and lumps and slabs on it.
struct Mound {
    pts: Vec<Vert>,
    tris: Vec<(u32, u32, u32, Look)>,
    low: f32, // the foot of the house's walls, over the base
}

impl Mound {
    fn new(r: &Ruin, pal: &Pal, step: f64) -> Mound {
        let s = &r.spec;
        let (hw, hd) = (0.5 * s.w, 0.5 * s.d);
        let what = rubble(r, pal);
        let vert = |u: f64, v: f64, add: f32| {
            let (full, off) = sample(r, u, v);
            Vert { u: u as f32, v: v as f32, full: full, off: off, add: add, skirt: u.abs() > hw || v.abs() > hd }
        };
        let mut m = Mound { pts: Vec::new(), tris: Vec::new(), low: (r.foot + 10.0 - s.base) as f32 };
        let (au, av) = (hw + 132.0, hd + 132.0);
        let nu = ((2.0 * au / step).floor() as i32) + 1;
        let nv = ((2.0 * av / step).floor() as i32) + 1;
        for j in 0..nv + 1 {
            for i in 0..nu + 1 {
                let n = j * 331 + i;
                let mut u = -au + 2.0 * au * (i as f64) / (nu as f64);
                let mut v = -av + 2.0 * av * (j as f64) / (nv as f64);
                if i > 0 && i < nu && j > 0 && j < nv {
                    u += step * 0.6 * (r.draw(n, 50) - 0.5);
                    v += step * 0.6 * (r.draw(n, 51) - 0.5);
                }
                let rough = step == STEP && u.abs() < hw - 16.0 && v.abs() < hd - 16.0;
                m.pts.push(vert(u, v, if rough { (r.draw(n, 52) as f32 - 0.5) * 5.0 } else { 0.0 }));
            }
        }
        for j in 0..nv {
            for i in 0..nu {
                let at = |i: i32, j: i32| (j * (nu + 1) + i) as u32;
                let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                if q.iter().any(|k| m.pts[*k as usize].full <= NEVER) {
                    continue;
                }
                // a patch is mostly of one thing
                let first = m.pts[q[0] as usize];
                let patch = hash2((first.u / 70.0).floor() as i32, (first.v / 70.0).floor() as i32, r.seed as i32 & 1023);
                for half in 0..2 {
                    let n = j * 661 + i * 2 + half;
                    let main = (patch * 5.0) as usize;
                    let k = if r.draw(n, 53) < 0.55 { main.min(4) } else { ((r.draw(n, 54) * 8.0) as usize).min(7) };
                    let mut l = what[k];
                    if r.draw(n, 55) < 0.11 {
                        l = look(62, 53, 45, MAT_DIRT);
                    } else {
                        l.col = l.col.scaled((0.84 + 0.3 * r.draw(n, 56)) as f32);
                    }
                    let (b, c) = if half == 0 { (q[1], q[2]) } else { (q[2], q[3]) };
                    m.tri(q[0], b, c, Vec3::new(0.0, 1.0, 0.0), l);
                }
            }
        }
        // lumps and slabs lying on it
        if step == STEP {
            let many = ((s.w + 100.0) * (s.d + 100.0) / 1500.0).floor().min(260.0) as i32;
            for k in 0..many {
                let draw = |n: i32| r.draw(k, 70 + n);
                let u = (draw(0) - 0.5) * (s.w + 110.0);
                let v = (draw(1) - 0.5) * (s.d + 110.0);
                let size = (4.0 + 9.0 * draw(2) * draw(3)) as f32;
                let tip_u = u + (draw(9) - 0.5) * size as f64;
                let tip_v = v + (draw(11) - 0.5) * size as f64;
                let tip = vert(tip_u, tip_v, 2.0 + 0.55 * size * draw(10) as f32);
                if tip.full <= NEVER || tip.at(1.0) < m.low + 1.0 {
                    continue;
                }
                let turn = (draw(4) * 6.2831853) as f32;
                let first = m.pts.len() as u32;
                let mut lost = false;
                for e in 0..3 {
                    let a = turn + 2.0943951 * (e as f32) + (draw(5 + e as i32) as f32 - 0.5) * 0.9;
                    let q = vert(u + (size * cos(a)) as f64, v + (size * sin(a)) as f64, -1.0);
                    lost = lost || q.full <= NEVER;
                    m.pts.push(q);
                }
                m.pts.push(tip);
                if lost {
                    continue;
                }
                let l = what[((draw(8) * 8.0) as usize).min(7)];
                for e in 0..3u32 {
                    let (a, b) = (first + e, first + (e + 1) % 3);
                    let (pa, pb) = (m.pts[a as usize], m.pts[b as usize]);
                    let way = Vec3::new(0.5 * (pa.u + pb.u) - u as f32, 6.0, 0.5 * (pa.v + pb.v) - v as f32);
                    m.tri(a, b, first + 3, way, l);
                }
            }
        }
        m
    }

    // A triangle that looks towards `out` when the heap is all there.
    fn tri(&mut self, a: u32, b: u32, c: u32, out: Vec3, l: Look) {
        let p = |k: u32| {
            let v = self.pts[k as usize];
            Vec3::new(v.u, v.at(1.0), v.v)
        };
        let (pa, pb, pc) = (p(a), p(b), p(c));
        if (pb - pa).cross(pc - pa).dot(out) > 0.0 {
            self.tris.push((a, c, b, l));
        } else {
            self.tris.push((a, b, c, l));
        }
    }

    fn emit(&self, map: &Map, heaped: f64, out: &mut Batch, at: &mut Vec<Vec3>) {
        let h = heaped as f32;
        at.clear();
        for v in self.pts.iter() {
            at.push(Vec3::new(v.u, v.at(h), v.v));
        }
        out.grain = GRAIN_NONE;
        let under = self.low - 6.0;
        // (within the walls it is a dusty floor in a dark room at first, and the pieces it is made of show as it comes up: who is in there sees it)
        let shown = (h * 5.0).min(1.0);
        let floor = Color::rgb(58, 50, 42);
        for (n, t) in self.tris.iter().enumerate() {
            let (a, b, c) = (at[t.0 as usize], at[t.1 as usize], at[t.2 as usize]);
            if a.y < under && b.y < under && c.y < under {
                continue;
            }
            let early = shown < 1.0 && !self.pts[t.0 as usize].skirt && !self.pts[t.1 as usize].skirt && !self.pts[t.2 as usize].skirt;
            out.mat = if early && shown < 0.5 { MAT_DIRT | MAT_INDOOR } else { t.3.mat };
            let col = charred(if early { floor.mix(t.3.col, shown) } else { t.3.col }, t.3.mat, map.burnt, n, map.salt);
            out.add_tri_pts(map.at(a), map.at(b), map.at(c), col);
        }
    }
}

// How long what an open house had within is seen, and how far down it has gone by then.
pub const INSIDE_SEEN: f64 = 0.35;

pub fn within_down(r: &Ruin) -> f32 {
    r.sunk(0.03) as f32
}

// The heap and the stubs alone, for far off.
pub fn coarse(r: &Ruin, pal: &Pal, ox: f64, oy: f64, out: &mut Batch) {
    let map = Map::of(r, ox, oy);
    let mut stubs = Soup::new();
    standing(r, pal, &mut stubs);
    map.emit(out, &stubs, stubs.look.len(), Quat::IDENTITY, Vec3::ZERO, true);
    Mound::new(r, pal, COARSE).emit(&map, 1.0, out, &mut Vec::new());
}

// A place where a crack may begin, along and up its wall, and which way it sets out (0: up, a quarter turn: along).
#[derive(Clone, Copy)]
struct Start {
    t: f32,
    h: f32,
    way: f32,
}

// One of the corners of an opening [from, to, under, over] by `draw`, mostly an upper one, going out and away from it.
fn corner(r: &[f32; 4], draw: f32) -> Start {
    let lower = draw < 0.2 && r[2] > UP + 24.0;
    let left = (draw * 37.0).fract() < 0.5;
    let out = if left { -1.0 } else { 1.0 };
    Start { t: if left { r[0] - 0.8 } else { r[1] + 0.8 }, h: if lower { r[2] - 0.8 } else { r[3] + 0.8 }, way: out * if lower { 2.3 } else { 0.65 } }
}

// The cracks in the outer walls of a house that is about to give way, `how_much` of them (0 to 1): thin ones from beside what is broken (`broken`),
// from a corner of a window or a door (`openings`) and from the foot of a wall, apart from each other, with a branch or two, growing as it gives way.
// About the middle of the footprint.
pub fn cracks(s: &HouseSpec, broken: &Vec<Cut>, openings: &Vec<Cut>, how_much: f32, out: &mut Batch) {
    if how_much <= 0.0 {
        return;
    }
    let (x, y) = town::house_centre(s);
    let map = Map::new(s, x, y);
    let (w, d) = (s.w as f32, s.d as f32);
    let top = (s.top() - s.base) as f32;
    let fm = s.front_b - s.d * 0.5;
    let seed = hash_int(s.lcx.floor() as i32, s.lcy.floor() as i32) as i32;
    let dark = look(58, 50, 45, 0);
    let mut lines = Soup::new();
    for side in 0..4 {
        let half = 0.5 * if side < 2 { w } else { d };
        let draw = |n: i32| hash2(seed ^ (side * 7919), n, 83) as f32;
        let rect = |c: &Cut| {
            let off = if c.along_i { s.shift } else { fm };
            [(c.lo - off) as f32, (c.hi - off) as f32, (c.z0 - s.base) as f32, (c.z1 - s.base) as f32]
        };
        let mut rects: Vec<[f32; 4]> = Vec::new();
        // where one may begin, the likeliest first
        let mut may: Vec<Start> = Vec::new();
        for c in broken.iter() {
            if c.side == side {
                let r = rect(c);
                may.push(corner(&r, draw(rects.len() as i32 * 3 + 1)));
                may.push(corner(&r, draw(rects.len() as i32 * 3 + 2)));
                rects.push(r);
            }
        }
        for c in openings.iter() {
            if c.side == side {
                let r = rect(c);
                may.push(corner(&r, draw(rects.len() as i32 * 3 + 3)));
                rects.push(r);
            }
        }
        for k in 0..3 {
            let t = (-1.0 + (k as f32 + 0.15 + 0.7 * draw(200 + k)) * 2.0 / 3.0) * (half - 6.0);
            may.push(Start { t: t, h: UP, way: (draw(210 + k) - 0.5) * 0.9 });
        }
        // no two close together, and only so many to a wall
        let most = 2 + (half / 110.0) as usize;
        let mut starts: Vec<Start> = Vec::new();
        for c in may.iter() {
            let free = !rects.iter().any(|r| c.t > r[0] && c.t < r[1] && c.h > r[2] && c.h < r[3]);
            let apart = starts.iter().all(|a| (a.t - c.t) * (a.t - c.t) + (a.h - c.h) * (a.h - c.h) > 80.0 * 80.0);
            if starts.len() < most && free && apart && c.t.abs() < half - 3.0 && c.h < top - 12.0 && c.h >= UP {
                starts.push(*c);
            }
        }
        for n in 0..starts.len() {
            let draw = |k: i32| hash2(seed ^ (side * 7919), 1000 + (n as i32) * 101 + k, 83) as f32;
            // the later ones of the list begin when more of it has gone
            let first = 0.6 * (n as f32) / (starts.len() as f32) * (0.6 + 0.4 * draw(1));
            let grown = ((how_much - first) / (1.0 - first)).max(0.0).min(1.0);
            let long = 60.0 + draw(2) * (0.55 * (top - UP)).min(150.0);
            let thick = 0.55 + 0.45 * how_much;
            // the crack itself, then its branches: (from where along it, how long and thick against it)
            let branches = [(0.0, 1.0, 1.0), (0.32 + 0.12 * draw(3), 0.45, 0.65), (0.6 + 0.12 * draw(4), 0.3, 0.5)];
            let mut from: [Option<Start>; 3] = [Some(starts[n]), None, None];
            let many = if draw(5) < 0.55 { 2 } else { 3 };
            for b in 0..many {
                let start = match from[b] {
                    Some(a) => a,
                    None => continue,
                };
                let done_before = long * branches[b].0;
                let length = long * branches[b].1;
                let reach = (long * grown - done_before).max(0.0).min(length);
                let thick = thick * branches[b].2;
                // first its way: along the wall and up, at each bend
                let (mut t, mut h, mut done) = (start.t, start.h, 0.0);
                let mut path: Vec<(f32, f32, f32)> = vec![(t, h, 0.0)];
                let mut step = 0;
                while done < reach - 0.5 && step < 40 {
                    let k = (b as i32) * 50 + step;
                    let seg = (5.0 + 7.0 * draw(10 + k)).min(reach - done);
                    // jagged, but it keeps its way
                    let zig = if step % 2 == 0 { 0.3 } else { -0.3 };
                    let a = start.way + zig + (draw(160 + k) - 0.5) * 0.9;
                    let (nt, nh) = (t + seg * sin(a), h + seg * cos(a));
                    let inside = rects.iter().any(|r| nt > r[0] && nt < r[1] && nh > r[2] && nh < r[3]);
                    if inside || nt.abs() > half - 1.5 || nh > top - 3.0 || nh < UP {
                        break;
                    }
                    t = nt;
                    h = nh;
                    done += seg;
                    step += 1;
                    path.push((t, h, done));
                    if b == 0 {
                        for c in 1..3 {
                            if from[c].is_none() && done > long * branches[c].0 {
                                let turn = if (draw(5 + c as i32) < 0.5) == (c == 1) { -1.0 } else { 1.0 };
                                from[c] = Some(Start { t: t, h: h, way: start.way + turn * (0.7 + 0.35 * draw(8 + c as i32)) });
                            }
                        }
                    }
                }
                // then itself: widest where it began, running out to nothing
                let p = |t: f32, h: f32| on_wall(w, d, side, t, h, -1.0);
                let mut edge: Option<(Vec3, Vec3)> = None;
                for n in 1..path.len() {
                    let (a, b) = (path[n - 1], path[n]);
                    let wide = |x: f32| thick * (1.0 - x / done).max(0.0);
                    let (dt, dh) = (b.0 - a.0, b.1 - a.1);
                    let len = (dt * dt + dh * dh).sqrt().max(0.001);
                    let (pt, ph) = (dh / len, -dt / len);
                    let (l0, r0) = match edge {
                        Some(e) => e,
                        None => (p(a.0 - pt * wide(a.2), a.1 - ph * wide(a.2)), p(a.0 + pt * wide(a.2), a.1 + ph * wide(a.2))),
                    };
                    let wb = wide(b.2);
                    let (l1, r1) = (p(b.0 - pt * wb, b.1 - ph * wb), p(b.0 + pt * wb, b.1 + ph * wb));
                    lines.quad(l0, r0, r1, l1, outward(side), dark);
                    edge = Some((l1, r1));
                }
            }
        }
    }
    map.emit(out, &lines, lines.look.len(), Quat::IDENTITY, Vec3::ZERO, true);
}

// Pre-breakage radiating fracture lines on partially damaged outer wall pieces (`0.0 < left < 0.75`).
// Offset at `-0.9` so it stays distinct from `cracks()` at `-1.0`.
pub fn wall_wear(s: &HouseSpec, worn: &[(Cut, f32)], out: &mut Batch) {
    if worn.is_empty() {
        return;
    }
    let (x, y) = town::house_centre(s);
    let map = Map::new(s, x, y);
    let (w, d) = (s.w as f32, s.d as f32);
    let top = (s.top() - s.base) as f32;
    let fm = s.front_b - s.d * 0.5;
    let seed = hash_int(s.lcx.floor() as i32, s.lcy.floor() as i32) as i32;
    let dark = look(52, 44, 40, 0);
    let mut lines = Soup::new();
    for (idx, &(cut, left)) in worn.iter().enumerate() {
        if cut.side < 0 || left <= 0.0 || left >= 0.75 {
            continue;
        }
        let side = cut.side % 4;
        let half = 0.5 * if side < 2 { w } else { d };
        let off = if cut.along_i { s.shift } else { fm };
        let t0 = (cut.lo - off) as f32;
        let t1 = (cut.hi - off) as f32;
        let h0 = (cut.z0 - s.base) as f32;
        let h1 = (cut.z1 - s.base) as f32;
        let damage = ((0.75 - left) / 0.75).max(0.0).min(1.0);
        let draw = |k: i32| hash2(seed ^ (side * 4999) ^ (idx as i32 * 97), k, 91) as f32;
        let ct = 0.5 * (t0 + t1) + (draw(1) - 0.5) * (t1 - t0) * 0.35;
        let ch = 0.5 * (h0 + h1) + (draw(2) - 0.5) * (h1 - h0) * 0.35;
        let count = 2 + (draw(3) * 3.0) as usize; // 2..=4
        let max_len = (10.0 + 36.0 * damage).min(0.65 * (t1 - t0).max(h1 - h0));
        let thick = 0.38 + 0.45 * damage;
        let p = |t: f32, h: f32| on_wall(w, d, side, t, h, -0.9);
        for b in 0..count {
            let base_ang = 6.2831853 * (b as f32) / (count as f32) + (draw(10 + b as i32) - 0.5) * 0.9;
            let len = max_len * (0.55 + 0.45 * draw(20 + b as i32));
            let segs = 3 + ((damage * 2.0) as i32);
            let (mut t, mut h, mut done) = (ct, ch, 0.0f32);
            let mut prev: Option<(Vec3, Vec3)> = None;
            for step in 0..segs {
                let sl = len / (segs as f32);
                let zig = if step % 2 == 0 { 0.28 } else { -0.28 };
                let ang = base_ang + zig + (draw(40 + b as i32 * 11 + step) - 0.5) * 0.55;
                let nt = (t + sl * sin(ang)).max(t0 + 1.0).min(t1 - 1.0).max(-half + 1.5).min(half - 1.5);
                let nh = (h + sl * cos(ang)).max(h0 + 1.0).min(h1 - 1.0).max(UP).min(top - 3.0);
                let (dt, dh) = (nt - t, nh - h);
                let seg_len = (dt * dt + dh * dh).sqrt();
                if seg_len < 0.5 {
                    break;
                }
                let (pt, ph) = (dh / seg_len, -dt / seg_len);
                let w0 = thick * (1.0 - done / len).max(0.0);
                let w1 = thick * (1.0 - (done + seg_len) / len).max(0.0);
                let (l0, r0) = match prev {
                    Some(e) => e,
                    None => (p(t - pt * w0, h - ph * w0), p(t + pt * w0, h + ph * w0)),
                };
                let (l1, r1) = (p(nt - pt * w1, nh - ph * w1), p(nt + pt * w1, nh + ph * w1));
                lines.quad(l0, r0, r1, l1, outward(side), dark);
                prev = Some((l1, r1));
                t = nt;
                h = nh;
                done += seg_len;
            }
        }
    }
    if !lines.look.is_empty() {
        map.emit(out, &lines, lines.look.len(), Quat::IDENTITY, Vec3::ZERO, true);
    }
}

// The ruins as the software renderer draws them: each made into a mesh when it lies, and as it is while it falls.
pub struct Plain {
    kept: Vec<(f64, f64, Batch)>, // those that lie, by the lot
    falling: Vec<(f64, f64, Broken)>,
    now: Batch,
    epoch: u32,
}

impl Plain {
    pub fn new() -> Plain {
        Plain { kept: Vec::new(), falling: Vec::new(), now: Batch::new(), epoch: 0 }
    }

    // What there is to draw within 300 m of the camera at (x, y), each batch with its place from the origin (ox, oy).
    pub fn list(&mut self, world: &mut World, x: f64, y: f64, ox: f64, oy: f64) -> Vec<(&Batch, Vec3)> {
        if world.epoch != self.epoch {
            self.epoch = world.epoch;
            self.kept.clear();
            self.falling.clear();
        }
        self.kept.retain(|k| world.ruins.list.iter().any(|r| r.spec.lcx == k.0 && r.spec.lcy == k.1));
        self.falling.retain(|k| world.ruins.list.iter().any(|r| r.spec.lcx == k.0 && r.spec.lcy == k.1 && !r.lies()));
        self.now = Batch::new();
        let mut lying: Vec<(usize, f64, f64)> = Vec::new();
        for n in 0..world.ruins.list.len() {
            let (lx, ly, rx, ry, age) = {
                let r = &world.ruins.list[n];
                (r.spec.lcx, r.spec.lcy, r.x, r.y, r.age)
            };
            if (rx - x).abs().max((ry - y).abs()) > 10000.0 || !world.ruins.list[n].bare && world.drawn_yet(lx, ly) {
                continue;
            }
            let have = self.kept.iter().position(|k| k.0 == lx && k.1 == ly);
            if age >= collapse::TAKES {
                if let Some(i) = have {
                    lying.push((i, rx, ry));
                    continue;
                }
            }
            let at = match self.falling.iter().position(|k| k.0 == lx && k.1 == ly) {
                Some(i) => i,
                None => {
                    let broken = {
                        let r = world.ruins.list.remove(n);
                        let b = break_up(world, &r);
                        world.ruins.list.insert(n, r);
                        b
                    };
                    self.falling.push((lx, ly, broken));
                    self.falling.len() - 1
                }
            };
            let r = &world.ruins.list[n];
            if age >= collapse::TAKES {
                let mut b = Batch::new();
                self.falling[at].2.draw(r, rx, ry, &mut b);
                self.falling[at].2.small(r, rx, ry, &mut b);
                b.finish();
                lying.push((self.kept.len(), rx, ry));
                self.kept.push((lx, ly, b));
            } else {
                self.falling[at].2.draw(r, ox, oy, &mut self.now);
                if age < INSIDE_SEEN {
                    self.falling[at].2.within_of(r, ox, oy, within_down(r), &mut self.now);
                }
            }
        }
        self.now.finish();
        let mut out: Vec<(&Batch, Vec3)> = Vec::new();
        for l in lying.iter() {
            out.push((&self.kept[l.0].2, Vec3::new(((l.1 - ox) * 0.01) as f32, 0.0, ((l.2 - oy) * 0.01) as f32)));
        }
        if self.now.triangle_count() > 0 {
            out.push((&self.now, Vec3::ZERO));
        }
        out
    }
}
