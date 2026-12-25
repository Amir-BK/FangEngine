// townprops - what stands in the gardens and along the streets of the towns, for the richer look only (Pal::rich): fences and hedges
// with a gate in line with the front door, paths, drives, lamps, wooden poles with wires, mailboxes, bins, benches, signs, hydrants,
// and in the back gardens sheds, washing lines and vegetable patches.
//
// Two halves. `list_props` is rules over plain data: from the houses and streets round a chunk it lists the props of that chunk (kind,
// place, direction, size). `add_props` turns the list into mesh and obstacles. So the rules can be checked without drawing
// (world/towncheck).
//
// A prop belongs to the chunk that holds its middle, and a line (a fence, a path) is cut where it crosses into the next chunk. Every
// prop is worked out from its owner (a house, a piece of street) and what stands within a few hundred units of it, never from what
// else is loaded or in what order, so neighbouring chunks agree. Draws are hashes of the place.

use fang::batch::{Batch, MAT_CONCRETE, MAT_DIRT, MAT_ENAMEL, MAT_FOLIAGE, MAT_GLASS, MAT_LAMP, MAT_LIT, MAT_PLAIN, MAT_SHINGLE, MAT_SIDING, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::biome::{DESERT, SWAMP};
use worldgen::edits::{self, chunk_of, Place};
use worldgen::hash::{hash2, js_round, roll};
use worldgen::isleroads::{FARM, YARD_GAP, YARD_W};
use worldgen::noise::smooth;
use worldgen::organic::{rpad_distance, OPiece};
use worldgen::organic_rng::{js_cos, js_sin};
use worldgen::roads::{region_of, KERB_W, KIND_STREET, OMT, OMT_F, ROAD_HALF, WN};
use worldgen::terrain::{pad_distance, Ctx};
use worldgen::zones::{spot_biome, zone_for_chunk, Lobes, ZONE_FOREST};

use crate::chunk::surf;
use crate::doors::Doors;
use crate::gfx::Pal;
use crate::housewalk::HouseWalk;
use crate::nightlights::{self, Lamp, LAMP_PORCH, LAMP_STREET};
use crate::obstacle::{Obstacle, KIND_FENCE, KIND_POLE};
use crate::shapes::{blob, jit, prism, pt, quad_pts, tri_pts};
use crate::sites::{self, Ask};
use crate::townsign::{CROSSING, LIMIT, NAMES, STOP};
use crate::town::{self, road_poly, road_slope, HouseSpec};

// Lines: (x, y) their middle, `len` along (ux, uy), `wid` across.
pub const PROP_PICKET: u8 = 0;
pub const PROP_HEDGE: u8 = 1;
pub const PROP_RAIL: u8 = 2;
pub const PROP_BOARD: u8 = 3;
pub const PROP_PATH: u8 = 4;
pub const PROP_DRIVE: u8 = 5;
pub const PROP_SLAB: u8 = 18; // the paving under a garden table
pub const PROP_SOIL: u8 = 19; // the earth of a vegetable patch or a flower bed
// Things: (x, y) their middle, (ux, uy) the way they face or run.
pub const PROP_LAMP: u8 = 6;
pub const PROP_POLE: u8 = 7;
pub const PROP_WIRE: u8 = 8; // (x, y) its start, len along (ux, uy): it hangs from one pole to the next
pub const PROP_MAILBOX: u8 = 9;
pub const PROP_BIN: u8 = 10;
pub const PROP_BENCH: u8 = 11;
pub const PROP_HYDRANT: u8 = 12;
pub const PROP_SIGN: u8 = 13;
pub const PROP_SHED: u8 = 14;
pub const PROP_WASHING: u8 = 15;
pub const PROP_VEG: u8 = 16;
pub const PROP_FLOWERS: u8 = 17;
pub const PROP_TABLE: u8 = 20; // a garden table with its chairs
pub const PROP_SHRUB: u8 = 21;
pub const PROP_PORCH: u8 = 22; // the ground under the steps of a front door, which town.rs draws: nothing grows there
const PORCH_BARE: u8 = 1; // the tint of the porch of a house an edit removed: it goes with the house (`removed`)
pub const PROP_PUMP: u8 = 23;
pub const PROP_WELL: u8 = 24;
pub const PROP_YARD: u8 = 25; // the gravel of a farm's yard, a strip (farm_yard)
pub const PROP_FURROW: u8 = 26; // the earth under a row of a farm's field, a strip; its tint the crop's
pub const PROP_CROP: u8 = 27; // the plants of such a row, a line
pub const PROP_KINDS: usize = 28;

#[derive(Clone, Copy)]
pub struct Prop {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub ux: f64,
    pub uy: f64,
    pub len: f64,
    pub wid: f64,
    pub tint: u8,  // which colour of its kind; for a fence bit 7: it closes its line (a post at both ends)
    pub seed: i32, // for the small differences between two of a kind
}

const RUN: f64 = 80.0; // a fence, hedge or wall is laid in runs no longer than this
const CHUNK: f64 = 1000.0;
const PLOT_REACH: f64 = 1500.0; // a house this far from a chunk can put something in it, or keep something of it away
const LINE_REACH: f64 = 1400.0; // the streets this far from a chunk are looked at

// The verge. A car parked at a lattice street stands half on the pavement; one in an organic street stays inside the asphalt.
pub const LAT_CLEAR: f64 = ROAD_HALF + 32.0; // nothing solid nearer the centre line of a lattice road
pub const ORG_CLEAR: f64 = 27.0; // nor nearer than this beyond the asphalt of an organic street (its kerb band is 25)
const SHOULDER: f64 = KERB_W;
const LAT_EDGE: f64 = ROAD_HALF; // half a lattice road with its kerbs
const LAT_FENCE: f64 = ROAD_HALF + 70.0; // the front fence of a lattice lot, from the road's centre line
const LAT_LAMP: f64 = ROAD_HALF + 43.0;
const LAT_POLE: f64 = ROAD_HALF + 46.0;
const LAT_POST: f64 = ROAD_HALF + 40.0; // a hydrant, a sign
const LAT_CORNER: f64 = ROAD_HALF + 42.0; // a name sign, from the centre lines of both roads
const LAT_BENCH: f64 = ROAD_HALF + 50.0;
const HOUSE_GAP: f64 = 30.0; // free beside a house: the body of a walker is 24 wide
const STRIP_MIN: f64 = 90.0; // a fence that leaves a neighbour less than this behind or beside the house is not put up

pub const GATE_HW: f64 = 30.0; // half the gap of a gate
pub const DOOR_HW: f64 = 36.0; // half the width kept free before a door
pub const DRIVE_HW: f64 = 50.0; // half a drive (a car is 90 wide)
const CELL_HALF: f64 = 480.0; // half a lattice lot
const ORG_LAMP_SPACE: f64 = 640.0; // from one lamp to the next along an organic street
const BUSH_SIDES: usize = 7;
const YARD_HW: f64 = 70.0; // half the way from a barn's door to the road
const YARD_DEEP: f64 = 150.0; // the yard before a barn
const GATE_WIDE: f64 = 140.0; // the gap in a field's fence: a car is 90 wide
const CROPS: [(u32, f64); 3] = [(0xc9ad55, 40.0), (0x5f9440, 22.0), (0x86a447, 52.0)]; // each crop's colour and height
const SLAB: f64 = 42.0; // the length of a slab of a path
const RAMP: f64 = 22.0; // a path or drive climbs onto the pavement over this far

const S_NONE: u8 = 0;
const S_PICKET: u8 = 1;
const S_HEDGE: u8 = 2;
const S_RAIL: u8 = 3;
const S_BOARD: u8 = 4;

// A house with its garden, in the house's own frame: `a` across the front, `f` towards the street.
#[derive(Clone, Copy)]
struct Plot {
    civic: u8,
    x: f64,
    y: f64,
    fx: f64,
    fy: f64,
    w: f64,
    d: f64,
    front_b: f64,
    shift: f64,
    door: f64,     // a of the front door
    edge: f64,     // f of the street's edge before the door
    drive_edge: f64, // and before the drive
    yard: f64,     // f of the front boundary (0: no room for one)
    back: f64,     // f of the back boundary
    left: f64,     // a of the side boundaries
    right: f64,
    own_left: bool, // this house puts up the side boundary (else its neighbour does)
    own_right: bool,
    own_back: bool,
    drive: f64,    // a of the drive's middle
    has_drive: bool,
    kerbed: bool, // a street's pavement lies at `edge`: paths and drives ramp up onto it
    grid: bool,
    town: bool,
    cx: i32,       // the lattice lot's cell
    cy: i32,
    front: i32,
    rank: i32,     // of two organic gardens that overlap, the lower keeps the ground
    hx: i32,       // what its draws are hashed from
    hy: i32,
    street: i32,   // what its street's draws are hashed from
    bare: bool,    // an edit removed the house: the garden stays, the porch goes
    farm: bool,    // a farmhouse or a barn of the island's roads
    tie: i32,      // a barn's: whose it is and where its field is (isleroads.rs, barns)
}

// A tree, a cactus or a rock that may stand here: what is kept off it.
#[derive(Clone, Copy)]
struct Spot {
    x: f64,
    y: f64,
    low: f64,  // radius for a fence
    wide: f64, // radius for a shed or anything with a top
}

struct Scene {
    cx: i32,
    cy: i32,
    lat: Vec<[f64; 4]>,  // lattice road segments near
    pieces: Vec<OPiece>, // organic street pieces near, and the stubs to the lattice
    plots: Vec<Plot>,
    spots: Vec<Spot>,
    out: Vec<Prop>,
}

fn draw(x: i32, y: i32, salt: i32) -> f64 {
    hash2(x, y, salt)
}

fn seg_point(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let vx = bx - ax;
    let vy = by - ay;
    let l2 = vx * vx + vy * vy;
    let mut t = 0.0;
    if l2 > 0.0 {
        t = (((px - ax) * vx + (py - ay) * vy) / l2).min(1.0).max(0.0);
    }
    let dx = px - (ax + t * vx);
    let dy = py - (ay + t * vy);
    (dx * dx + dy * dy).sqrt()
}

fn side_of(ax: f64, ay: f64, bx: f64, by: f64, px: f64, py: f64) -> f64 {
    (bx - ax) * (py - ay) - (by - ay) * (px - ax)
}

// Distance between two segments (0 where they cross).
pub fn seg_dist(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64, dx: f64, dy: f64) -> f64 {
    let d1 = side_of(ax, ay, bx, by, cx, cy);
    let d2 = side_of(ax, ay, bx, by, dx, dy);
    let d3 = side_of(cx, cy, dx, dy, ax, ay);
    let d4 = side_of(cx, cy, dx, dy, bx, by);
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return 0.0;
    }
    seg_point(ax, ay, cx, cy, dx, dy).min(seg_point(bx, by, cx, cy, dx, dy)).min(seg_point(cx, cy, ax, ay, bx, by)).min(seg_point(dx, dy, ax, ay, bx, by))
}

// Distance between a segment and a box [a0, a1] x [f0, f1] in the same frame.
fn seg_box(pa: f64, pf: f64, qa: f64, qf: f64, a0: f64, a1: f64, f0: f64, f1: f64) -> f64 {
    if (pa >= a0 && pa <= a1 && pf >= f0 && pf <= f1) || (qa >= a0 && qa <= a1 && qf >= f0 && qf <= f1) {
        return 0.0;
    }
    let d = seg_dist(pa, pf, qa, qf, a0, f0, a1, f0);
    let e = seg_dist(pa, pf, qa, qf, a1, f0, a1, f1);
    let g = seg_dist(pa, pf, qa, qf, a1, f1, a0, f1);
    let h = seg_dist(pa, pf, qa, qf, a0, f1, a0, f0);
    d.min(e).min(g).min(h)
}

impl Plot {
    fn at(&self, a: f64, f: f64) -> (f64, f64) {
        (self.x - self.fy * a + self.fx * f, self.y + self.fx * a + self.fy * f)
    }

    fn local(&self, x: f64, y: f64) -> (f64, f64) {
        let dx = x - self.x;
        let dy = y - self.y;
        (-self.fy * dx + self.fx * dy, self.fx * dx + self.fy * dy)
    }

    fn of_spec(s: &HouseSpec) -> Plot {
        Plot {
            civic: s.civic,
            x: s.lcx,
            y: s.lcy,
            fx: s.fx,
            fy: s.fy,
            w: s.w,
            d: s.d,
            front_b: s.front_b,
            shift: s.shift,
            door: s.door(),
            edge: 0.0,
            drive_edge: 0.0,
            yard: 0.0,
            back: 0.0,
            left: 0.0,
            right: 0.0,
            own_left: true,
            own_right: true,
            own_back: true,
            drive: 0.0,
            has_drive: false,
            kerbed: false,
            grid: false,
            town: true,
            cx: 0,
            cy: 0,
            front: 0,
            rank: 0,
            hx: 0,
            hy: 0,
            street: 0,
            bare: false,
            farm: false,
            tie: 0,
        }
    }
}

// ---------------------------------------------------------------- the rules

fn near_box(cx: i32, cy: i32, x0: f64, y0: f64, x1: f64, y1: f64, reach: f64) -> bool {
    let bx = (cx as f64) * CHUNK;
    let by = (cy as f64) * CHUNK;
    x1 >= bx - reach && x0 <= bx + CHUNK + reach && y1 >= by - reach && y0 <= by + CHUNK + reach
}

fn lot_of_cell(ctx: &Ctx, x: i32, y: i32) -> i32 {
    for k in 0..ctx.nlots {
        if ctx.lots[k].x == x && ctx.lots[k].y == y {
            return k as i32;
        }
    }
    -1
}

fn streets(ctx: &Ctx, sc: &mut Scene) {
    for k in 0..ctx.lat.nseg {
        let s = ctx.lat.seg[k];
        let ax = (s[0] as f64) * OMT_F;
        let ay = (s[1] as f64) * OMT_F;
        let bx = (s[2] as f64) * OMT_F;
        let by = (s[3] as f64) * OMT_F;
        if near_box(sc.cx, sc.cy, ax.min(bx), ay.min(by), ax.max(bx), ay.max(by), LINE_REACH) {
            sc.lat.push([ax, ay, bx, by]);
        }
    }
    for k in 0..ctx.opieces.len() {
        let p = ctx.opieces[k];
        if near_box(sc.cx, sc.cy, p.x1.min(p.x2), p.y1.min(p.y2), p.x1.max(p.x2), p.y1.max(p.y2), LINE_REACH) {
            sc.pieces.push(p);
        }
    }
    for k in 0..ctx.ostubs.len() {
        let g = ctx.ostubs[k];
        let ex = (g.kx as f64) * OMT_F;
        let ey = (g.ky as f64) * OMT_F;
        if near_box(sc.cx, sc.cy, ex.min(g.gx), ey.min(g.gy), ex.max(g.gx), ey.max(g.gy), LINE_REACH) {
            sc.lat.push([ex, ey, g.gx, g.gy]);
        }
    }
}

// The style of the front boundary of a street: most houses of a street follow it.
fn front_style(plot: &Plot) -> u8 {
    let mut r = draw(plot.street, 7, 301);
    if draw(plot.hx, plot.hy, 302) < 0.22 {
        r = draw(plot.hx, plot.hy, 303); // this house does its own thing
    }
    if !plot.town {
        return if r < 0.45 { S_RAIL } else { S_NONE };
    }
    if r < 0.36 {
        S_PICKET
    } else if r < 0.66 {
        S_HEDGE
    } else if r < 0.78 {
        S_RAIL
    } else {
        S_NONE
    }
}

// The style of the side and back boundaries.
fn side_style(plot: &Plot) -> u8 {
    let mut r = draw(plot.street, 11, 304);
    if draw(plot.hx, plot.hy, 305) < 0.3 {
        r = draw(plot.hx, plot.hy, 306);
    }
    if !plot.town {
        return if r < 0.5 { S_RAIL } else { S_NONE };
    }
    if r < 0.4 {
        S_BOARD
    } else if r < 0.62 {
        S_HEDGE
    } else if r < 0.82 {
        S_RAIL
    } else {
        S_NONE
    }
}

fn grid_plot(ctx: &Ctx, k: usize) -> Plot {
    let lot = ctx.lots[k];
    let s = town::grid_spec_of(&ctx.seed, &lot, 0.0);
    let mut p = Plot::of_spec(&s);
    p.bare = town::house_gone(&ctx.edits, &s);
    p.grid = true;
    p.kerbed = true;
    p.town = lot.town;
    p.cx = lot.x;
    p.cy = lot.y;
    p.front = lot.front;
    p.hx = lot.x;
    p.hy = lot.y;
    // the road line the house faces: the whole line through one town draws as one street
    let across = lot.front == 1 || lot.front == 3;
    let line = if across { lot.x + if lot.front == 1 { 1 } else { -1 } } else { lot.y + if lot.front == 2 { 1 } else { -1 } };
    let town = region_of(if across { lot.y } else { lot.x });
    p.street = (line.wrapping_mul(2) + if across { 1 } else { 0 }).wrapping_mul(131).wrapping_add(town);
    p.edge = OMT_F - LAT_EDGE;
    p.drive_edge = p.edge;
    p.yard = OMT_F - LAT_FENCE;
    p.back = -CELL_HALF;
    p.left = -CELL_HALF;
    p.right = CELL_HALF;
    // a drive beside the house, on the side with more room
    let room_r = CELL_HALF - (s.w * 0.5 + s.shift);
    let room_l = CELL_HALF - (s.w * 0.5 - s.shift);
    let side = if room_r >= room_l { 1.0 } else { -1.0 };
    if room_r.max(room_l) >= 2.0 * DRIVE_HW + 16.0 && draw(p.hx, p.hy, 307) < 0.75 {
        p.has_drive = true;
        p.drive = side * (CELL_HALF - DRIVE_HW - 12.0);
    }
    p
}

// How far along `f` from the house the street's kerb band begins (a march towards it), or -1 if none is near. From the context's
// own pieces round the door, so that the answer does not depend on which chunk asks.
fn reach_street(ctx: &Ctx, p: &Plot, a: f64) -> f64 {
    // a petrol station's kiosk stands at the back of its lot, so its street is farther off
    // (a barn may stand as far back as that again behind its house)
    let (look, far) = if p.civic == worldgen::civic::FUEL { (1100.0, 720.0) } else if p.civic == worldgen::civic::BARN { (2300.0, 1650.0) } else { (700.0, 420.0) };
    let q = p.at(a, p.front_b);
    let mut near: Vec<OPiece> = Vec::new();
    for k in 0..ctx.opieces.len() {
        let s = ctx.opieces[k];
        if seg_point(q.0, q.1, s.x1, s.y1, s.x2, s.y2) < look {
            near.push(s);
        }
    }
    let mut f = p.front_b;
    for _i in 0..24 {
        let q = p.at(a, f);
        let mut gap = 1.0e9;
        for k in 0..near.len() {
            let s = near[k];
            let g = seg_point(q.0, q.1, s.x1, s.y1, s.x2, s.y2) - s.hw - SHOULDER;
            if g < gap {
                gap = g;
            }
        }
        if gap < 1.5 {
            return f;
        }
        f += gap.min(60.0);
        if f > p.front_b + far {
            break;
        }
    }
    -1.0
}

fn organic_plot(ctx: &Ctx, k: usize) -> Plot {
    let lot = ctx.olots[k];
    let s = town::organic_spec_of(&ctx.seed, &lot);
    let mut p = Plot::of_spec(&s);
    p.bare = town::house_gone(&ctx.edits, &s);
    p.rank = lot.idx;
    p.farm = lot.tx == FARM;
    p.tie = if p.civic == worldgen::civic::BARN { lot.ty } else { 0 };
    p.hx = lot.x.floor() as i32;
    p.hy = lot.y.floor() as i32;
    let edge = reach_street(ctx, &p, p.door);
    if edge > 0.0 {
        p.edge = edge;
        p.kerbed = true;
        // the front boundary stands a little inside the garden, clear of the steps
        if edge - p.front_b >= 88.0 {
            p.yard = edge - 30.0;
        }
    } else {
        p.edge = p.front_b + 60.0;
    }
    // houses of one stretch of street mostly agree: the street point before the door, on a coarse grid
    let q = p.at(p.door, p.edge + 100.0);
    let gx = (q.0 / 2600.0).floor() as i32;
    let gy = (q.1 / 2600.0).floor() as i32;
    p.street = gx.wrapping_mul(8191).wrapping_add(gy);
    p.back = p.front_b - p.d - 230.0;
    if p.civic == worldgen::civic::BARN {
        // no garden of its own
        p.back = p.front_b - p.d;
        p.left = p.shift - p.w * 0.5;
        p.right = p.shift + p.w * 0.5;
    }
    p
}

// The side and back boundaries of an organic garden: halfway to the neighbour, where that leaves room to pass on both sides.
fn organic_sides(ctx: &Ctx, sc: &mut Scene, k: usize) {
    let p = sc.plots[k];
    let mut gap = [400.0f64; 2]; // to the neighbour's wall, left and right
    let mut rank = [-1i32; 2];
    let mut need = [2.0 * HOUSE_GAP + 10.0; 2]; // room for a fence between the two walls: more where it is the neighbour's back wall
    let wall = p.front_b - p.d;
    let mut behind = wall - p.back; // free behind the back wall: the whole garden, or as far as the wall of a house there
    let mut back_rank = -1i32;
    let mut yard_side = [false; 2]; // on this side lies the yard to the house's barn: no fence
    for j in 0..ctx.olots.len() {
        let lot = ctx.olots[j];
        let apart = (lot.x - p.x).abs() + (lot.y - p.y).abs();
        if apart < 1.0 || apart > 2000.0 {
            continue;
        }
        let o = Plot::of_spec(&town::organic_spec_of(&ctx.seed, &lot));
        if o.civic == worldgen::civic::BARN {
            if p.farm && lot.ty / 4 == p.rank {
                let side = if p.local(lot.x, lot.y).0 < p.shift { 0 } else { 1 };
                yard_side[side] = true;
            }
            continue;
        }
        let mut a0 = 1.0e9;
        let mut a1 = -1.0e9;
        let mut f0 = 1.0e9;
        let mut f1 = -1.0e9;
        for c in 0..4 {
            let q = o.at(o.shift + if c & 1 == 0 { -0.5 * o.w } else { 0.5 * o.w }, o.front_b - if c & 2 == 0 { 0.0 } else { o.d });
            let l = p.local(q.0, q.1);
            a0 = l.0.min(a0);
            a1 = l.0.max(a1);
            f0 = l.1.min(f0);
            f1 = l.1.max(f1);
        }
        if f1 < wall - 2.0 * (wall - p.back) || f0 > p.edge {
            continue;
        }
        if f1 <= wall && a1 > p.shift - p.w * 0.5 && a0 < p.shift + p.w * 0.5 {
            if back_rank < 0 || wall - f1 < behind {
                behind = wall - f1;
                back_rank = lot.idx;
            }
            continue;
        }
        if f1 < p.back {
            continue;
        }
        let mid = (a0 + a1) * 0.5 - p.shift;
        let side = if mid < 0.0 { 0 } else { 1 };
        let g = if side == 0 { p.shift - p.w * 0.5 - a1 } else { a0 - p.shift - p.w * 0.5 };
        if g < gap[side] {
            gap[side] = g;
            rank[side] = lot.idx;
            let mine = p.at(p.shift, p.front_b - p.d * 0.5);
            need[side] = if o.local(mine.0, mine.1).1 < o.front_b - o.d { 2.0 * STRIP_MIN } else { 2.0 * HOUSE_GAP + 10.0 };
        }
    }
    let mut at = [0.0f64; 2];
    let mut own = [true; 2];
    for side in 0..2 {
        let near = rank[side] >= 0 && gap[side] < 180.0;
        let m = if near { gap[side] * 0.5 } else { 90.0 };
        // too narrow for a fence between two walls: leave the passage open
        own[side] = !near || (gap[side] >= need[side] && p.rank < rank[side]);
        at[side] = m.max(HOUSE_GAP);
    }
    let drive_side = if gap[1] >= gap[0] { 1 } else { 0 };
    let sg = if drive_side == 1 { 1.0 } else { -1.0 };
    let room = gap[drive_side];
    let has = room >= 2.0 * DRIVE_HW + 60.0 && p.edge - p.front_b >= 60.0 && p.civic != worldgen::civic::FUEL && draw(p.hx, p.hy, 307) < 0.7;
    let q = &mut sc.plots[k];
    q.left = p.shift - p.w * 0.5 - at[0];
    q.right = p.shift + p.w * 0.5 + at[1];
    q.own_left = own[0] && !yard_side[0];
    q.own_right = own[1] && !yard_side[1];
    if back_rank >= 0 {
        q.back = wall - (behind * 0.5).max(HOUSE_GAP);
        q.own_back = behind >= 2.0 * STRIP_MIN && p.rank < back_rank;
    }
    let drive = p.shift + sg * (p.w * 0.5 + DRIVE_HW + 14.0);
    if has && !overgrown(ctx, &p, drive) {
        let edge = reach_street(ctx, &p, drive);
        q.has_drive = true;
        q.drive = drive;
        q.drive_edge = if edge > p.front_b + 40.0 { edge } else { p.edge };
        if drive_side == 1 {
            q.right = q.right.max(q.drive + DRIVE_HW + 10.0);
        } else {
            q.left = q.left.min(q.drive - DRIVE_HW - 10.0);
        }
        // the fence beyond the drive stands farther out than halfway
        let out = if drive_side == 1 { q.right - p.shift } else { p.shift - q.left } - p.w * 0.5;
        if rank[drive_side] >= 0 && room - out < STRIP_MIN {
            if drive_side == 1 {
                q.own_right = false;
            } else {
                q.own_left = false;
            }
        }
    }
}

fn plots(ctx: &Ctx, sc: &mut Scene) {
    for k in 0..ctx.nlots {
        let lot = ctx.lots[k];
        let x = (lot.x * OMT) as f64;
        let y = (lot.y * OMT) as f64;
        if near_box(sc.cx, sc.cy, x, y, x, y, PLOT_REACH) {
            let p = grid_plot(ctx, k);
            sc.plots.push(p);
        }
    }
    let first = sc.plots.len();
    for k in 0..ctx.olots.len() {
        let lot = ctx.olots[k];
        // (a barn's yard reaches farther than a house's garden)
        let reach = if lot.civic == worldgen::civic::BARN { PLOT_REACH + 800.0 } else { PLOT_REACH };
        // (no garden, fence or path round the lodge in the mountains, nor at the places of places.rs)
        if !crate::lodge::is(lot.civic) && !crate::wharf::is(lot.civic) && (!ctx.seed.civic || !worldgen::civic::fixed(lot.civic) || worldgen::civic::park(lot.civic)) && near_box(sc.cx, sc.cy, lot.px, lot.py, lot.px, lot.py, reach) {
            let p = organic_plot(ctx, k);
            sc.plots.push(p);
        }
    }
    for k in first..sc.plots.len() {
        if sc.plots[k].civic != worldgen::civic::BARN {
            organic_sides(ctx, sc, k);
        }
    }
}

// The tree, cactus or rock that may stand on tile (gx, gy) of the 200-unit grid. This follows the rules of scatter.rs add_scatter
// (the draws, and the roads, pads and airfields it keeps off) and leans to "something is there": if those rules change, change
// these. towncheck compares the props with the obstacles of the built world.
fn spot_on(ctx: &Ctx, lobes: &mut Lobes, gx: i32, gy: i32) -> Option<Spot> {
    let rt = roll(gx, gy, 21);
    if rt >= 0.5 && rt <= 0.91 {
        return None; // nothing in any biome
    }
    let x = ((gx as f64) + 0.15 + 0.7 * roll(gx, gy, 22)) * 200.0;
    let y = ((gy as f64) + 0.15 + 0.7 * roll(gx, gy, 23)) * 200.0;
    let forest = zone_for_chunk(&ctx.seed, &ctx.lakes, lobes, (x / CHUNK).floor() as i32, (y / CHUNK).floor() as i32) == ZONE_FOREST;
    let bi = spot_biome(&ctx.seed, x, y);
    let mut tree_p = if forest { 0.5 } else { 0.2 };
    let mut rock_p = 0.05;
    let mut cactus_p = 0.0;
    if bi == DESERT {
        tree_p = 0.0;
        cactus_p = crate::scatter::cactus_chance(bi, x, y);
        rock_p = 0.09;
    } else if bi == SWAMP {
        tree_p = if forest { 0.4 } else { 0.28 };
        rock_p = 0.02;
    }
    let is_tree = crate::scatter::grows(&ctx.seed, forest, rt, tree_p, x, y);
    let is_cactus = !is_tree && cactus_p > 0.0 && rt < tree_p + cactus_p;
    let is_rock = !is_tree && !is_cactus && rt > 1.0 - rock_p * worldgen::clearings::rocks(&ctx.seed, x, y);
    if !is_tree && !is_cactus && !is_rock {
        return None;
    }
    if ctx.on_pad(x, y) || ctx.road_reach(x, y) < LAT_FENCE || !ctx.air_clear(x, y, crate::scatter::AIR_CLEAR) {
        return None;
    }
    if is_rock {
        let r = 18.0 + 40.0 * roll(gx, gy, 24);
        return Some(Spot { x: x, y: y, low: r, wide: r });
    }
    Some(Spot { x: x, y: y, low: 14.0, wide: if is_tree { 60.0 } else { 22.0 } })
}

fn spots(ctx: &Ctx, sc: &mut Scene) {
    let mut lobes = Lobes::new();
    for jj in -1..6 {
        for ii in -1..6 {
            if let Some(s) = spot_on(ctx, &mut lobes, sc.cx * 5 + ii, sc.cy * 5 + jj) {
                sc.spots.push(s);
            }
        }
    }
}

// Does something grow where a drive would run?
fn overgrown(ctx: &Ctx, p: &Plot, drive: f64) -> bool {
    let mut lobes = Lobes::new();
    let mut f = p.front_b - 140.0;
    while f < p.edge {
        let q = p.at(drive, f);
        let gx = (q.0 / 200.0).floor() as i32;
        let gy = (q.1 / 200.0).floor() as i32;
        for jj in -1..2 {
            for ii in -1..2 {
                if let Some(s) = spot_on(ctx, &mut lobes, gx + ii, gy + jj) {
                    let l = p.local(s.x, s.y);
                    if (l.0 - drive).abs() < DRIVE_HW + s.low && l.1 > p.front_b - 140.0 - s.low && l.1 < p.edge + s.low {
                        return true;
                    }
                }
            }
        }
        f += 100.0;
    }
    false
}

const NOBODY: usize = 1 << 30;

// What a candidate may ignore.
const AGAINST_WALL: u32 = 1; // it stands against its own house
const TALL: u32 = 2; // it has a top: keep clear of crowns too

// May something solid stand along (x0, y0)-(x1, y1), reaching r to each side? `own` is the house that wants it.
fn free(ctx: &Ctx, sc: &Scene, x0: f64, y0: f64, x1: f64, y1: f64, r: f64, own: usize, how: u32) -> bool {
    for k in 0..sc.lat.len() {
        let s = sc.lat[k];
        if seg_dist(x0, y0, x1, y1, s[0], s[1], s[2], s[3]) < LAT_CLEAR + r {
            return false;
        }
    }
    for k in 0..sc.pieces.len() {
        let s = sc.pieces[k];
        if seg_dist(x0, y0, x1, y1, s.x1, s.y1, s.x2, s.y2) < s.hw + ORG_CLEAR + r {
            return false;
        }
    }
    let mx = (x0 + x1) * 0.5;
    let my = (y0 + y1) * 0.5;
    for k in 0..sc.plots.len() {
        let p = sc.plots[k];
        if (p.x - mx).abs() > 1300.0 || (p.y - my).abs() > 1300.0 {
            continue;
        }
        let a = p.local(x0, y0);
        let b = p.local(x1, y1);
        let gap = if k == own && (how & AGAINST_WALL) != 0 { 2.0 } else { HOUSE_GAP };
        if seg_box(a.0, a.1, b.0, b.1, p.shift - p.w * 0.5, p.shift + p.w * 0.5, p.front_b - p.d, p.front_b) < gap + r {
            return false;
        }
        // a petrol station's forecourt, its price board, and the verge before them: cars come in there
        if p.civic == worldgen::civic::FUEL && !p.bare {
            let half = forecourt_half(&p);
            if seg_box(a.0, a.1, b.0, b.1, p.shift - half - 56.0, p.shift + half + 10.0, p.front_b, p.edge + 110.0) < r {
                return false;
            }
        }
        // the way to the door
        let half = if p.civic == worldgen::civic::BARN { YARD_HW } else { DOOR_HW };
        if seg_box(a.0, a.1, b.0, b.1, p.door - half, p.door + half, p.front_b, p.edge + 4.0) < r {
            return false;
        }
        if p.has_drive && seg_box(a.0, a.1, b.0, b.1, p.drive - DRIVE_HW - 2.0, p.drive + DRIVE_HW + 2.0, p.front_b - 140.0, p.drive_edge + 4.0) < r {
            return false;
        }
    }
    for k in 0..sc.spots.len() {
        let s = sc.spots[k];
        let need = if (how & TALL) != 0 { s.wide } else { s.low };
        if seg_point(s.x, s.y, x0, y0, x1, y1) < need + r {
            return false;
        }
    }
    for k in 0..2 {
        let x = if k == 0 { x0 } else { x1 };
        let y = if k == 0 { y0 } else { y1 };
        if ctx.depth(x, y) > -40.0 || !ctx.air_clear(x, y, 260.0) {
            return false;
        }
    }
    true
}

// Is (x, y) inside the garden of an organic neighbour that has the ground before house `own`?
fn taken(sc: &Scene, own: usize, x: f64, y: f64) -> bool {
    let me = sc.plots[own];
    for k in 0..sc.plots.len() {
        let p = sc.plots[k];
        if k == own || p.grid || me.grid || p.rank >= me.rank || (p.x - x).abs() > 1300.0 || (p.y - y).abs() > 1300.0 {
            continue;
        }
        let a = p.local(x, y);
        if a.0 > p.left + 4.0 && a.0 < p.right - 4.0 && a.1 > p.back + 4.0 && a.1 < p.front_b + 40.0 {
            return true;
        }
    }
    false
}

fn inside_chunk(sc: &Scene, x: f64, y: f64) -> bool {
    let x0 = (sc.cx as f64) * CHUNK;
    let y0 = (sc.cy as f64) * CHUNK;
    x >= x0 && x < x0 + CHUNK && y >= y0 && y < y0 + CHUNK
}

fn put(sc: &mut Scene, kind: u8, x: f64, y: f64, ux: f64, uy: f64, len: f64, wid: f64, tint: u8, seed: i32) {
    if inside_chunk(sc, x, y) {
        sc.out.push(Prop { kind: kind, x: x, y: y, ux: ux, uy: uy, len: len, wid: wid, tint: tint, seed: seed });
    }
}

// Lays the part of a line that lies in this chunk (cut where it crosses the chunk's border). `last`: it ends its line.
fn lay(sc: &mut Scene, kind: u8, x0: f64, y0: f64, x1: f64, y1: f64, wid: f64, tint: u8, seed: i32, last: bool) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 4.0 {
        return;
    }
    let bx = (sc.cx as f64) * CHUNK;
    let by = (sc.cy as f64) * CHUNK;
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    for axis in 0..2 {
        let p = if axis == 0 { x0 - bx } else { y0 - by };
        let d = if axis == 0 { dx } else { dy };
        if d.abs() < 1.0e-9 {
            if p < 0.0 || p >= CHUNK {
                return;
            }
        } else {
            let a = -p / d;
            let b = (CHUNK - p) / d;
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    if (t1 - t0) * len < 2.0 {
        return;
    }
    let tm = (t0 + t1) * 0.5;
    let t = tint | if last && t1 >= 0.999 { 128 } else { 0 };
    put(sc, kind, x0 + dx * tm, y0 + dy * tm, dx / len, dy / len, (t1 - t0) * len, wid, t, seed);
}

fn style_kind(style: u8) -> u8 {
    if style == S_PICKET {
        PROP_PICKET
    } else if style == S_HEDGE {
        PROP_HEDGE
    } else if style == S_RAIL {
        PROP_RAIL
    } else {
        PROP_BOARD
    }
}

fn style_width(style: u8) -> f64 {
    if style == S_HEDGE {
        18.0
    } else {
        8.0
    }
}

// A boundary of house `own` from (a0, f0) to (a1, f1): laid in equal runs, each only where it is free.
fn boundary(ctx: &Ctx, sc: &mut Scene, own: usize, style: u8, a0: f64, f0: f64, a1: f64, f1: f64, tint: u8) {
    if style == S_NONE {
        return;
    }
    let p = sc.plots[own];
    let da = a1 - a0;
    let df = f1 - f0;
    let len = (da * da + df * df).sqrt();
    if len < 16.0 {
        return;
    }
    let n = ((len / RUN).ceil() as i32).max(1);
    let wid = style_width(style);
    for i in 0..n {
        let s = (i as f64) / (n as f64);
        let t = ((i + 1) as f64) / (n as f64);
        let q = p.at(a0 + da * s, f0 + df * s);
        let r = p.at(a0 + da * t, f0 + df * t);
        if !free(ctx, sc, q.0, q.1, r.0, r.1, wid * 0.5, own, 0) || taken(sc, own, (q.0 + r.0) * 0.5, (q.1 + r.1) * 0.5) {
            continue;
        }
        // (the next run is judged by the same rules, so a post closes this one wherever the line stops)
        let mut end = i + 1 == n;
        if !end {
            let u = ((i + 2) as f64) / (n as f64);
            let v = p.at(a0 + da * u, f0 + df * u);
            end = !free(ctx, sc, r.0, r.1, v.0, v.1, wid * 0.5, own, 0) || taken(sc, own, (r.0 + v.0) * 0.5, (r.1 + v.1) * 0.5);
        }
        lay(sc, style_kind(style), q.0, q.1, r.0, r.1, wid, tint, p.hx.wrapping_mul(31).wrapping_add(p.hy).wrapping_add(i), end);
    }
}

// The front boundary between a0 and a1, with the gate before the door and the gap of the drive.
fn front_line(ctx: &Ctx, sc: &mut Scene, own: usize, style: u8, a0: f64, a1: f64, tint: u8) {
    let p = sc.plots[own];
    let mut lo = [p.door - GATE_HW, p.drive - DRIVE_HW - 4.0];
    let mut hi = [p.door + GATE_HW, p.drive + DRIVE_HW + 4.0];
    let gaps = if p.has_drive { 2 } else { 1 };
    if gaps == 2 && lo[1] < lo[0] {
        let t = lo[0];
        lo[0] = lo[1];
        lo[1] = t;
        let u = hi[0];
        hi[0] = hi[1];
        hi[1] = u;
    }
    let mut from = a0;
    for g in 0..gaps {
        if lo[g] > from {
            boundary(ctx, sc, own, style, from, p.yard, lo[g].min(a1), p.yard, tint);
        }
        from = from.max(hi[g]);
    }
    if a1 > from {
        boundary(ctx, sc, own, style, from, p.yard, a1, p.yard, tint);
    }
}

fn thing(ctx: &Ctx, sc: &mut Scene, own: usize, kind: u8, a: f64, f: f64, ua: f64, uf: f64, len: f64, wid: f64, how: u32, tint: u8) -> bool {
    let p = sc.plots[own];
    let c = p.at(a, f);
    let q = p.at(a - ua * len * 0.5, f - uf * len * 0.5);
    let r = p.at(a + ua * len * 0.5, f + uf * len * 0.5);
    if !free(ctx, sc, q.0, q.1, r.0, r.1, wid * 0.5, own, how) || taken(sc, own, c.0, c.1) {
        return false;
    }
    // the direction in the world: `a` runs along (-fy, fx), `f` along (fx, fy)
    let ux = -p.fy * ua + p.fx * uf;
    let uy = p.fx * ua + p.fy * uf;
    put(sc, kind, c.0, c.1, ux, uy, len, wid, tint, p.hx.wrapping_mul(131).wrapping_add(p.hy).wrapping_add(kind as i32));
    true
}

// A path or a drive: flat on the ground, so nothing to keep clear of but the street it ends at.
fn strip(sc: &mut Scene, own: usize, kind: u8, a: f64, f0: f64, f1: f64, wid: f64) {
    let p = sc.plots[own];
    if f1 - f0 < 8.0 {
        return;
    }
    let q = p.at(a, f0);
    let r = p.at(a, f1);
    // the end of a path or drive at a street is marked (bit 7), and which kind of street (bit 6: a lattice road, its kerb higher)
    let street = (kind == PROP_PATH || kind == PROP_DRIVE) && p.kerbed;
    let mut tint = if street && p.grid { 64 } else { 0 };
    if kind == PROP_PORCH && p.bare {
        tint = PORCH_BARE;
    }
    lay(sc, kind, q.0, q.1, r.0, r.1, wid, tint, 0, street);
}

// Half the width of a petrol station's paving: its canopy's (premises::canopy_half).
fn forecourt_half(p: &Plot) -> f64 {
    p.w * 0.5 + 20.0
}

// The paving before a public building, from `a0` to `a1`. A strip belongs to the one chunk its middle line is in and is cut off at that
// chunk's edge, so one as wide as this is laid in parts that meet at the edge; on a slanting lot, which the edge crosses at an angle,
// in narrow ones.
fn forecourt(ctx: &Ctx, sc: &mut Scene, own: usize, a0: f64, a1: f64) {
    let p = sc.plots[own];
    let mut a = a0;
    while a < a1 - 0.5 {
        // (a station's is wide and deep, and follows its street in parts)
        let station = p.civic == worldgen::civic::FUEL;
        let end = part_end(&p, a, if station { a1.min(a + 64.0) } else { a1 });
        let mid = (a + end) * 0.5;
        let mut edge = p.edge;
        if station && !p.grid && p.kerbed {
            let here = reach_street(ctx, &p, mid);
            if here > p.front_b + 40.0 {
                edge = here;
            }
        }
        strip(sc, own, PROP_DRIVE, mid, p.front_b, edge, end - a);
        a = end;
    }
}

// Flat ground work of house `own` along `a`, `wid` deep, at `f`.
fn patch(sc: &mut Scene, own: usize, kind: u8, a: f64, f: f64, len: f64, wid: f64) {
    let p = sc.plots[own];
    let q = p.at(a - len * 0.5, f);
    let r = p.at(a + len * 0.5, f);
    lay(sc, kind, q.0, q.1, r.0, r.1, wid, 0, 0, false);
}

// Along a garden from `a0` to `a1`: a place in its corner on side `sg` for a thing reaching `half` along it.
fn corner(a0: f64, a1: f64, sg: f64, half: f64) -> f64 {
    if sg > 0.0 {
        a1 - half
    } else {
        a0 + half
    }
}

// Where a part of paving that starts at `a` ends, so that the parts meet at a chunk's edge (a strip belongs to the one chunk its
// middle line is in and is cut off at that chunk's edge): at the edge, or on a slanting lot, which the edge crosses at an angle, narrow.
fn part_end(p: &Plot, a: f64, a1: f64) -> f64 {
    let along_x = p.fx.abs() < 1.0e-6;
    let along_y = p.fy.abs() < 1.0e-6;
    if along_x || along_y {
        let base = if along_x { p.x } else { p.y };
        let way = if along_x { -p.fy } else { p.fx };
        let here = (base + (a + 0.01) * way) / CHUNK;
        let next = if way > 0.0 { here.floor() + 1.0 } else { here.ceil() - 1.0 };
        a1.min((next * CHUNK - base) / way)
    } else {
        a1.min(a + 32.0)
    }
}

// Strips of kind `kind` over a0..a1 by f0..f1 of plot `own`. On a slanting lot they are narrow only where a chunk's edge crosses them.
fn area(sc: &mut Scene, own: usize, kind: u8, a0: f64, a1: f64, f0: f64, f1: f64) {
    let p = sc.plots[own];
    let slant = p.fx.abs() >= 1.0e-6 && p.fy.abs() >= 1.0e-6;
    let chunk = |q: (f64, f64)| ((q.0 / CHUNK).floor(), (q.1 / CHUNK).floor());
    let mut a = a0;
    while a < a1 - 0.5 {
        let end = if slant {
            let wide = a1.min(a + 60.0);
            let here = chunk(p.at(a, f0));
            if chunk(p.at(a, f1)) == here && chunk(p.at(wide, f0)) == here && chunk(p.at(wide, f1)) == here { wide } else { a1.min(a + 12.0) }
        } else {
            part_end(&p, a, a1)
        };
        strip(sc, own, kind, (a + end) * 0.5, f0, f1, end - a);
        a = end;
    }
}

// A barn's ground: the gravel way from its door to the road, a yard before it, a cross way to its farmhouse's door, and beside it
// (where isleroads.rs found room) a field of rows with a rail fence round it and a gap towards the road.
fn farm_yard(ctx: &Ctx, sc: &mut Scene, k: usize) {
    let p = sc.plots[k];
    if p.bare {
        return;
    }
    let (hw, front) = (p.w * 0.5, p.front_b);
    // (no strip over another: they would flicker)
    area(sc, k, PROP_YARD, -hw, hw, front - 12.0, front + YARD_DEEP);
    area(sc, k, PROP_YARD, -YARD_HW, YARD_HW, front + YARD_DEEP, p.edge);
    for j in 0..ctx.olots.len() {
        let lot = ctx.olots[j];
        if lot.tx != FARM || lot.civic != 0 || lot.idx != p.tie / 4 {
            continue;
        }
        let (a, f) = p.local(lot.x, lot.y);
        let before = f + lot.d * 0.5; // the house's front
        let (f0, mut f1) = (before + 20.0, (before + 130.0).min(p.edge - 10.0));
        // to the side of the yard, or where the house stands farther forward than it reaches, to the way
        let mut from = YARD_HW;
        if f0 < front + YARD_DEEP {
            f1 = f1.min(front + YARD_DEEP);
            from = hw;
        }
        if a < 0.0 {
            area(sc, k, PROP_YARD, a, -from, f0, f1);
        } else {
            area(sc, k, PROP_YARD, from, a, f0, f1);
        }
    }
    let side = if p.tie % 4 == 1 { 1.0 } else if p.tie % 4 == 2 { -1.0 } else { return };
    let (near, far) = (side * (hw + YARD_GAP), side * (hw + YARD_GAP + YARD_W));
    let (lo, hi) = (near.min(far), near.max(far));
    let (f0, f1) = (front - p.d - 40.0, front);
    let wood = (draw(p.hx, p.hy, 361) * 3.0) as u8;
    let mid = (lo + hi) * 0.5;
    boundary(ctx, sc, k, S_RAIL, lo, f0, hi, f0, wood);
    boundary(ctx, sc, k, S_RAIL, lo, f0, lo, f1, wood);
    boundary(ctx, sc, k, S_RAIL, hi, f0, hi, f1, wood);
    boundary(ctx, sc, k, S_RAIL, lo, f1, mid - GATE_WIDE * 0.5, f1, wood);
    boundary(ctx, sc, k, S_RAIL, mid + GATE_WIDE * 0.5, f1, hi, f1, wood);
    let crop = ((draw(p.hx, p.hy, 362) * 3.0) as u8).min(2);
    for row in 0..6 {
        let a = lo + 30.0 + (row as f64) * (YARD_W - 60.0) / 5.0;
        let q = p.at(a, f0 + 24.0);
        let r = p.at(a, f1 - 30.0);
        lay(sc, PROP_FURROW, q.0, q.1, r.0, r.1, 30.0, crop, 0, false);
        lay(sc, PROP_CROP, q.0, q.1, r.0, r.1, 14.0, crop, p.hx.wrapping_mul(31).wrapping_add(row), false);
    }
}

// (a thing is put only in its own chunk, but what lies under it may reach into the next one: every chunk asks the same question)
fn plot_props(ctx: &Ctx, sc: &mut Scene, k: usize) {
    let p = sc.plots[k];
    let hx = p.hx;
    let hy = p.hy;
    if p.civic == worldgen::civic::BARN {
        farm_yard(ctx, sc, k);
        return;
    }
    if p.civic != 0 {
        // Paved forecourt. No garden fence, shrub or residential driveway across the bays.
        let width = if p.civic == worldgen::civic::FIRE { p.w - 20.0 } else if p.civic == worldgen::civic::FUEL { 2.0 * forecourt_half(&p) } else { 144.0 };
        forecourt(ctx, sc, k, p.shift - width * 0.5, p.shift + width * 0.5);
        return;
    }
    let front = front_style(&p);
    let side = side_style(&p);
    let paint = (draw(p.street, 3, 309) * 3.0) as u8;
    let wood = (draw(hx, hy, 310) * 3.0) as u8;

    // the way to the door and the drive
    strip(sc, k, PROP_PORCH, p.door, p.front_b, p.front_b + 48.0, 88.0);
    if p.edge > p.front_b + 40.0 {
        strip(sc, k, PROP_PATH, p.door, p.front_b + 40.0, p.edge, 46.0);
    }
    if p.has_drive {
        strip(sc, k, PROP_DRIVE, p.drive, p.front_b - 140.0, p.drive_edge, 2.0 * DRIVE_HW);
    }

    // boundaries
    if p.grid {
        if p.yard > 0.0 {
            front_line(ctx, sc, k, front, -CELL_HALF, CELL_HALF, paint);
        }
        // the cell's back and side edges: of two lots that share one, the one with the lower cell puts it up
        let lx = -(p.fy as i32);
        let ly = p.fx as i32;
        for e in 0..3 {
            let (nx, ny) = if e == 0 { (p.cx - p.fx as i32, p.cy - p.fy as i32) } else if e == 1 { (p.cx + lx, p.cy + ly) } else { (p.cx - lx, p.cy - ly) };
            let n = lot_of_cell(ctx, nx, ny);
            if n >= 0 && (ny < p.cy || (ny == p.cy && nx < p.cx)) {
                continue;
            }
            if e == 0 {
                boundary(ctx, sc, k, side, -CELL_HALF, -CELL_HALF, CELL_HALF, -CELL_HALF, wood);
            } else {
                let a = if e == 1 { CELL_HALF } else { -CELL_HALF };
                boundary(ctx, sc, k, side, a, -CELL_HALF, a, CELL_HALF, wood);
            }
        }
        // and on into the front garden, in the street's style
        if p.yard > CELL_HALF {
            boundary(ctx, sc, k, front, CELL_HALF, CELL_HALF, CELL_HALF, p.yard, paint);
            let n = lot_of_cell(ctx, p.cx - lx, p.cy - ly);
            if n < 0 || ctx.lots[n as usize].front != p.front {
                boundary(ctx, sc, k, front, -CELL_HALF, CELL_HALF, -CELL_HALF, p.yard, paint);
            }
        }
    } else {
        let to = if p.yard > 0.0 { p.yard } else { p.front_b };
        if p.yard > 0.0 {
            front_line(ctx, sc, k, front, p.left, p.right, paint);
        }
        if p.own_back {
            boundary(ctx, sc, k, side, p.left, p.back, p.right, p.back, wood);
        }
        if p.own_left {
            boundary(ctx, sc, k, side, p.left, p.back, p.left, to, wood);
        }
        if p.own_right {
            boundary(ctx, sc, k, side, p.right, p.back, p.right, to, wood);
        }
    }

    // before the house: the mailbox by the gate, bins and a bench against the wall, flowers under the windows
    let other = if p.has_drive && p.drive > p.shift { -1.0 } else { 1.0 };
    let line = if p.yard > 0.0 { p.yard } else { p.edge - 24.0 };
    if p.edge > p.front_b + 50.0 && draw(hx, hy, 311) < 0.75 {
        let s = if draw(hx, hy, 312) < 0.5 { -1.0 } else { 1.0 };
        thing(ctx, sc, k, PROP_MAILBOX, p.door + s * (GATE_HW + 16.0), line + if p.yard > 0.0 { -12.0 } else { 0.0 }, 1.0, 0.0, 14.0, 14.0, 0, (draw(hx, hy, 313) * 3.0) as u8);
    }
    if draw(hx, hy, 314) < 0.6 {
        let a = p.shift + other * (p.w * 0.5 - 34.0);
        if thing(ctx, sc, k, PROP_BIN, a, p.front_b + 16.0, 1.0, 0.0, 22.0, 22.0, AGAINST_WALL, (draw(hx, hy, 315) * 3.0) as u8) && draw(hx, hy, 316) < 0.5 {
            thing(ctx, sc, k, PROP_BIN, a - other * 30.0, p.front_b + 16.0, 1.0, 0.0, 22.0, 22.0, AGAINST_WALL, (draw(hx, hy, 317) * 3.0) as u8);
        }
    }
    if draw(hx, hy, 318) < 0.25 {
        thing(ctx, sc, k, PROP_BENCH, p.shift - other * (p.w * 0.25 + 30.0), p.front_b + 16.0, 1.0, 0.0, 66.0, 20.0, AGAINST_WALL, wood);
    } else if draw(hx, hy, 319) < 0.6 {
        for s in 0..2 {
            let sg = if s == 0 { -1.0 } else { 1.0 };
            // from the end of the wall to the door
            let end = p.shift + sg * (p.w * 0.5 - 24.0);
            let door = p.door + sg * (DOOR_HW + 16.0);
            let a = (end + door) * 0.5;
            let len = ((end - door) * sg).min(170.0);
            if len < 50.0 {
                continue;
            }
            if thing(ctx, sc, k, PROP_FLOWERS, a, p.front_b + 12.0, 1.0, 0.0, len, 18.0, AGAINST_WALL, (draw(hx, hy, 320) * 4.0) as u8) {
                patch(sc, k, PROP_SOIL, a, p.front_b + 11.0, len + 8.0, 22.0);
            }
        }
    }

    // Leave the doorstep, bins and mailbox clear. The spout faces the street.
    if ctx.seed.civic && draw(hx, hy, 1581) < 0.25 {
        let tint = (draw(hx, hy, 1582) * 2.0) as u8;
        let a = p.shift + other * (p.w * 0.5 - 56.0);
        let front = line - p.front_b > 100.0 && (a - p.door).abs() > 110.0
            && thing(ctx, sc, k, PROP_PUMP, a, p.front_b + 63.0, 1.0, 0.0, 50.0, 50.0, 0, tint);
        if !front {
            let side = p.shift + other * (p.w * 0.5 + 84.0);
            if side > p.left + 48.0 && side < p.right - 48.0 {
                thing(ctx, sc, k, PROP_PUMP, side, p.front_b - 38.0, 1.0, 0.0, 50.0, 50.0, 0, tint);
            }
        }
    }

    // the back garden
    let wall = p.front_b - p.d;
    let depth = wall - p.back;
    if depth < 130.0 {
        return;
    }
    let s = if draw(hx, hy, 321) < 0.5 { -1.0 } else { 1.0 };
    let (a0, a1) = (p.left + 24.0, p.right - 24.0);
    // A well takes the shed corner in some gardens. Reserve the space to turn the crank.
    let well = ctx.seed.civic && depth > 180.0 && a1 - a0 > 330.0 && draw(hx, hy, 1583) < 0.14
        && thing(ctx, sc, k, PROP_WELL, corner(a0, a1, s, 54.0), p.back + 62.0, 1.0, 0.0, 98.0, 80.0, TALL, (draw(hx, hy, 1584) * 2.0) as u8);
    if !well && draw(hx, hy, 322) < 0.55 {
        thing(ctx, sc, k, PROP_SHED, corner(a0, a1, s, 54.0), p.back + 56.0, 1.0, 0.0, 96.0, 74.0, TALL, (draw(hx, hy, 323) * 3.0) as u8);
    }
    if draw(hx, hy, 324) < 0.6 && thing(ctx, sc, k, PROP_VEG, corner(a0, a1, -s, 90.0), p.back + 80.0, 1.0, 0.0, 160.0, 96.0, 0, (draw(hx, hy, 325) * 3.0) as u8) {
        patch(sc, k, PROP_SOIL, corner(a0, a1, -s, 90.0), p.back + 80.0, 160.0, 96.0);
    }
    if draw(hx, hy, 328) < 0.6 {
        let a = p.shift - s * (p.w * 0.22);
        let f = wall - 58.0;
        if thing(ctx, sc, k, PROP_TABLE, a, f, 1.0, 0.0, 70.0, 56.0, TALL, (draw(hx, hy, 329) * 3.0) as u8) {
            patch(sc, k, PROP_SLAB, a, f, 140.0, 100.0);
        }
    }
    // shrubs along the boundaries of the gardens that are looked after
    if draw(hx, hy, 342) < 0.7 {
        let mut a = a0 + 130.0;
        let mut i = 0;
        while a < a1 - 100.0 && i < 8 {
            if draw(hx.wrapping_add(i), hy, 343) < 0.55 {
                thing(ctx, sc, k, PROP_SHRUB, a, p.back + 28.0, 1.0, 0.0, 30.0, 30.0, 0, (draw(hx, hy.wrapping_add(i), 344) * 4.0) as u8);
            }
            a += 115.0;
            i += 1;
        }
        let mut f = p.back + 190.0;
        let mut j = 0;
        while f < wall - 20.0 && j < 6 {
            for side in 0..2 {
                if draw(hx.wrapping_add(j), hy.wrapping_add(side), 345) < 0.35 {
                    let a = if side == 0 { p.left + 26.0 } else { p.right - 26.0 };
                    thing(ctx, sc, k, PROP_SHRUB, a, f, 0.0, 1.0, 30.0, 30.0, 0, (draw(hx.wrapping_add(j), hy, 346) * 4.0) as u8);
                }
            }
            f += 140.0;
            j += 1;
        }
    }
    if (!well || depth > 250.0) && draw(hx, hy, 326) < 0.6 {
        let f = wall - 54.0 - 0.2 * (depth - 130.0);
        thing(ctx, sc, k, PROP_WASHING, p.shift + s * (p.w * 0.16), f, 1.0, 0.0, 150.0, 10.0, TALL, 0);
    }
    if depth > 200.0 && draw(hx, hy, 327) < 0.35 {
        thing(ctx, sc, k, PROP_BENCH, p.shift - s * (p.w * 0.25), wall - 20.0, 1.0, 0.0, 66.0, 20.0, AGAINST_WALL, wood);
    }
}

// Something on the verge: kept like anything solid, but owned by no house.
fn verge(ctx: &Ctx, sc: &mut Scene, kind: u8, x: f64, y: f64, ux: f64, uy: f64, wid: f64, tint: u8, seed: i32) {
    if free(ctx, sc, x, y, x, y, wid * 0.5, NOBODY, 0) {
        put(sc, kind, x, y, ux, uy, wid, wid, tint, seed);
    }
}

// The wooden poles of a lattice street: whether it has them, and on which side (+1: to the left going east or south).
fn pole_side(line: i32, along: i32, horizontal: bool) -> f64 {
    let key = line.wrapping_mul(2) + if horizontal { 0 } else { 1 };
    let town = region_of(along);
    if draw(key, town, 330) >= 0.62 {
        return 0.0;
    }
    if draw(key, town, 331) < 0.5 {
        -1.0
    } else {
        1.0
    }
}

// The streets of the lattice towns: a lamp a block, poles with their wires along one side of many streets, now and then a hydrant,
// a bench or a sign, and a name sign at the corners.
fn lattice_props(ctx: &Ctx, sc: &mut Scene) {
    for k in 0..ctx.lat.nseg {
        let s = ctx.lat.seg[k];
        if ctx.lat.at(s[0], s[1]) != KIND_STREET || ctx.lat.at(s[2], s[3]) != KIND_STREET {
            continue;
        }
        let ax = (s[0] as f64) * OMT_F;
        let ay = (s[1] as f64) * OMT_F;
        let horizontal = s[1] == s[3];
        let dx = if horizontal { 1.0 } else { 0.0 };
        let dy = if horizontal { 0.0 } else { 1.0 };
        if !near_box(sc.cx, sc.cy, ax, ay, ax + dx * OMT_F, ay + dy * OMT_F, 700.0) {
            continue;
        }
        let nx = -dy;
        let ny = dx;
        let poles = pole_side(if horizontal { s[1] } else { s[0] }, if horizontal { s[0] } else { s[1] }, horizontal);
        let hx = s[0].wrapping_mul(2) + if horizontal { 0 } else { 1 };
        let hy = s[1];
        // the lamp: across from the poles, else side by side down the street
        let lamp = if poles != 0.0 { -poles } else if (s[0].wrapping_add(s[1]) & 1) == 0 { 1.0 } else { -1.0 };
        let t = 480.0 + 160.0 * (draw(hx, hy, 332) - 0.5);
        verge(ctx, sc, PROP_LAMP, ax + dx * t + nx * lamp * LAT_LAMP, ay + dy * t + ny * lamp * LAT_LAMP, -nx * lamp, -ny * lamp, 10.0, 0, 0);
        if poles != 0.0 {
            for i in 0..2 {
                let tp = 240.0 + 480.0 * (i as f64);
                let px = ax + dx * tp + nx * poles * LAT_POLE;
                let py = ay + dy * tp + ny * poles * LAT_POLE;
                if !free(ctx, sc, px, py, px, py, 6.0, NOBODY, 0) {
                    continue;
                }
                put(sc, PROP_POLE, px, py, dx, dy, 12.0, 12.0, 0, hx.wrapping_add(hy));
                // the wire to the next pole, if the street goes on and that pole stands
                let on = i == 0 || ctx.lat.at(s[2] + (dx as i32), s[3] + (dy as i32)) == KIND_STREET;
                let qx = px + dx * 480.0;
                let qy = py + dy * 480.0;
                if on && inside_chunk(sc, px, py) && free(ctx, sc, qx, qy, qx, qy, 6.0, NOBODY, 0) {
                    sc.out.push(Prop { kind: PROP_WIRE, x: px, y: py, ux: dx, uy: dy, len: 480.0, wid: 1.6, tint: 0, seed: 0 });
                }
            }
        }
        let side = if draw(hx, hy, 333) < 0.5 { 1.0 } else { -1.0 };
        if draw(hx, hy, 334) < 0.22 {
            let t = 340.0;
            verge(ctx, sc, PROP_HYDRANT, ax + dx * t + nx * side * LAT_POST, ay + dy * t + ny * side * LAT_POST, dx, dy, 14.0, 0, 0);
        }
        if draw(hx, hy, 335) < 0.16 {
            let t = 640.0;
            verge(ctx, sc, PROP_BENCH, ax + dx * t + nx * side * LAT_BENCH, ay + dy * t + ny * side * LAT_BENCH, -nx * side, -ny * side, 20.0, 1, 0);
        }
        if ctx.seed.civic {
            // A sign looks back along the approaching lane from its right shoulder.
            for end in 0..2 {
                let dir = if horizontal { 1 } else { 2 };
                let way = if end == 0 { dir } else { (dir + 2) & 3 };
                let marks = crate::street::arm_marks(ctx, s[2 * end], s[2 * end + 1], way);
                if !marks.0 && !marks.1 {
                    continue;
                }
                let sign = if marks.0 { STOP } else { CROSSING };
                let back = if end == 0 { 1.0 } else { -1.0 };
                let t = end as f64 * OMT_F + back * (crate::street::mark_reach(marks) + 22.0);
                verge(ctx, sc, PROP_SIGN, ax + dx * t - nx * back * LAT_POST, ay + dy * t - ny * back * LAT_POST, dx * back, dy * back, 8.0, sign, 0);
            }
        } else if draw(hx, hy, 336) < 0.16 {
            let t = 800.0;
            verge(ctx, sc, PROP_SIGN, ax + dx * t - nx * side * LAT_POST, ay + dy * t - ny * side * LAT_POST, dx, dy, 8.0, 1 + (draw(hx, hy, 337) * 2.0) as u8, 0);
        }
    }
    // a name sign on one corner of most junctions
    for gy in 0..WN {
        for gx in 0..WN {
            let x = ctx.lat.x0 + gx;
            let y = ctx.lat.y0 + gy;
            if ctx.lat.kind[(gy * WN + gx) as usize] != KIND_STREET {
                continue;
            }
            let px = (x as f64) * OMT_F;
            let py = (y as f64) * OMT_F;
            if !near_box(sc.cx, sc.cy, px, py, px, py, 200.0) {
                continue;
            }
            let ew = ctx.lat.at(x - 1, y) != 0 || ctx.lat.at(x + 1, y) != 0;
            let ns = ctx.lat.at(x, y - 1) != 0 || ctx.lat.at(x, y + 1) != 0;
            if !ew || !ns || draw(x, y, 338) >= 0.7 {
                continue;
            }
            let sx = if draw(x, y, 339) < 0.5 { 1.0 } else { -1.0 };
            let sy = if draw(x, y, 340) < 0.5 { 1.0 } else { -1.0 };
            let tint = if ctx.seed.civic { NAMES } else { 0 };
            verge(ctx, sc, PROP_SIGN, px + sx * LAT_CORNER, py + sy * LAT_CORNER, 1.0, 0.0, 8.0, tint, x.wrapping_add(y));
        }
    }
}

fn in_town(ctx: &Ctx, x: f64, y: f64) -> bool {
    for i in 0..ctx.otowns.len() {
        let t = ctx.otowns[i];
        let dx = x - t[0];
        let dy = y - t[1];
        if dx * dx + dy * dy < t[2] * t[2] {
            return true;
        }
    }
    false
}

// Lamps (and now and then a hydrant) along the organic streets: one wherever the distance along the street's own direction passes a
// multiple of the spacing, so that the pieces of a street carry one row between them and no chunk needs the whole street.
fn organic_props(ctx: &Ctx, sc: &mut Scene) {
    for k in 0..sc.pieces.len() {
        let p = sc.pieces[k];
        if p.hw < 70.0 || !near_box(sc.cx, sc.cy, p.x1.min(p.x2), p.y1.min(p.y2), p.x1.max(p.x2), p.y1.max(p.y2), 300.0) || !in_town(ctx, (p.x1 + p.x2) * 0.5, (p.y1 + p.y2) * 0.5) {
            continue;
        }
        let mut dx = p.x2 - p.x1;
        let mut dy = p.y2 - p.y1;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1.0 {
            continue;
        }
        dx /= len;
        dy /= len;
        let mut x0 = p.x1;
        let mut y0 = p.y1;
        if dx < -0.35 || (dx < 0.35 && dy < 0.0) {
            x0 = p.x2;
            y0 = p.y2;
            dx = -dx;
            dy = -dy;
        }
        let s0 = x0 * dx + y0 * dy;
        let mut n = (s0 / ORG_LAMP_SPACE).ceil();
        while n * ORG_LAMP_SPACE < s0 + len {
            let t = n * ORG_LAMP_SPACE - s0;
            let side = if ((n as i64) & 1) == 0 { 1.0 } else { -1.0 };
            let nx = -dy * side;
            let ny = dx * side;
            let off = p.hw + SHOULDER + 12.0;
            verge(ctx, sc, PROP_LAMP, x0 + dx * t + nx * off, y0 + dy * t + ny * off, -nx, -ny, 10.0, 0, 0);
            let hx = (x0 + dx * t).floor() as i32;
            let hy = (y0 + dy * t).floor() as i32;
            if ctx.seed.civic && draw(hx, hy, 341) > 0.82 {
                verge(ctx, sc, PROP_SIGN, x0 + dx * t - nx * off, y0 + dy * t - ny * off, dx * side, dy * side, 8.0, LIMIT, 0);
            } else if draw(hx, hy, 341) < 0.2 {
                verge(ctx, sc, PROP_HYDRANT, x0 + dx * t - nx * off, y0 + dy * t - ny * off, dx, dy, 14.0, 0, 0);
            }
            n += 1.0;
        }
    }
}

// The props of chunk (cx, cy), from a context of that chunk or of one beside it (towncheck compares the two): the seed's own, with an
// edit file's removals and then its placings.
pub fn list_props(ctx: &Ctx, cx: i32, cy: i32, out: &mut Vec<Prop>) {
    list_edited(ctx, cx, cy, out, &mut Vec::new());
}

// What an edit file's removal calls a prop of this kind; edits::BUSH (only `all` takes it) for what no name fits.
fn edit_kind(kind: u8) -> u8 {
    match kind {
        PROP_PICKET | PROP_RAIL | PROP_BOARD => edits::FENCE,
        PROP_HEDGE => edits::HEDGE,
        PROP_PATH => edits::PATH,
        PROP_DRIVE | PROP_YARD => edits::DRIVE,
        PROP_SLAB => edits::PAVING,
        PROP_SOIL | PROP_FURROW => edits::SOIL,
        PROP_LAMP => edits::LAMP,
        PROP_POLE => edits::POLE,
        PROP_MAILBOX => edits::MAILBOX,
        PROP_BIN => edits::BIN,
        PROP_BENCH => edits::BENCH,
        PROP_HYDRANT => edits::HYDRANT,
        PROP_SIGN => edits::SIGN,
        PROP_SHED => edits::SHED,
        PROP_WASHING => edits::WASHING,
        PROP_VEG | PROP_CROP => edits::VEG,
        PROP_FLOWERS => edits::FLOWERS,
        PROP_TABLE => edits::TABLE,
        PROP_SHRUB => edits::SHRUB,
        _ => edits::BUSH,
    }
}

// Is a prop of the seed's own taken away? A wire goes with either of its poles; the ground before a door goes only with its house.
fn removed(ctx: &Ctx, p: &Prop) -> bool {
    if p.kind == PROP_PUMP || p.kind == PROP_WELL {
        return false;
    }
    if p.kind == PROP_PORCH {
        return p.tint == PORCH_BARE;
    }
    if p.kind == PROP_WIRE {
        return ctx.edits.gone(edits::POLE, p.x, p.y) || ctx.edits.gone(edits::POLE, p.x + p.ux * p.len, p.y + p.uy * p.len);
    }
    ctx.edits.gone(edit_kind(p.kind), p.x, p.y)
}

// A thing an edit file places, with the length and width the towns give their own; None for what is not dressing. It faces `turn`:
// a lamp's arm, a mailbox's flag, a shed's door, a bench's front.
fn placed_prop(p: &Place) -> Option<Prop> {
    let a = p.turn * (3.141592653589793 / 180.0);
    let (mut ux, mut uy) = (js_cos(a), js_sin(a));
    let hx = js_round(p.x) as i32;
    let hy = js_round(p.y) as i32;
    let pick = hash2(hx, hy, 361);
    let (kind, len, wid, tint) = match p.kind {
        edits::LAMP => (PROP_LAMP, 10.0, 10.0, 0),
        edits::MAILBOX => (PROP_MAILBOX, 14.0, 14.0, (pick * 3.0) as u8),
        edits::BIN => (PROP_BIN, 22.0, 22.0, (pick * 3.0) as u8),
        edits::BENCH => (PROP_BENCH, 20.0, 20.0, 1),
        edits::HYDRANT => (PROP_HYDRANT, 14.0, 14.0, 0),
        edits::SIGN => (PROP_SIGN, 8.0, 8.0, 1 + (pick * 2.0) as u8),
        edits::SHED => (PROP_SHED, 96.0, 74.0, (pick * 3.0) as u8),
        edits::TABLE => (PROP_TABLE, 70.0, 56.0, (pick * 3.0) as u8),
        edits::SHRUB => (PROP_SHRUB, 30.0, 30.0, (pick * 4.0) as u8),
        _ => return None,
    };
    // a shed's door is on its side +v: u is a quarter turn back from where the door looks
    if kind == PROP_SHED {
        let t = ux;
        ux = uy;
        uy = -t;
    }
    let seed = hx.wrapping_mul(131).wrapping_add(hy).wrapping_add(kind as i32);
    Some(Prop { kind: kind, x: p.x, y: p.y, ux: ux, uy: uy, len: len, wid: wid, tint: tint, seed: seed })
}

// list_props, with the removed props in `gone` and the number of the first placed one in the list returned (its length when none).
fn list_edited(ctx: &Ctx, cx: i32, cy: i32, out: &mut Vec<Prop>, gone: &mut Vec<Prop>) -> usize {
    generated_props(ctx, cx, cy, out);
    if ctx.edits.removals.len() > 0 || ctx.hpads.len() > 0 {
        let mut kept = 0;
        for i in 0..out.len() {
            if removed(ctx, &out[i]) {
                gone.push(out[i]);
            } else {
                out[kept] = out[i];
                kept += 1;
            }
        }
        out.truncate(kept);
    }
    let first = out.len();
    for i in 0..ctx.edits.places.len() {
        let p = ctx.edits.places[i];
        if chunk_of(p.x) == cx && chunk_of(p.y) == cy {
            if let Some(q) = placed_prop(&p) {
                out.push(q);
            }
        }
    }
    first
}

// The seed's own props of chunk (cx, cy).
fn generated_props(ctx: &Ctx, cx: i32, cy: i32, out: &mut Vec<Prop>) {
    let mut sc = Scene { cx: cx, cy: cy, lat: Vec::new(), pieces: Vec::new(), plots: Vec::new(), spots: Vec::new(), out: Vec::new() };
    streets(ctx, &mut sc);
    plots(ctx, &mut sc);
    out.clear();
    if sc.plots.len() == 0 && sc.pieces.len() == 0 && !town_near(ctx, cx, cy) {
        return;
    }
    spots(ctx, &mut sc);
    for k in 0..sc.plots.len() {
        let p = sc.plots[k];
        // (a garden reaches less than this from its house's origin)
        if near_box(cx, cy, p.x, p.y, p.x, p.y, if p.civic == worldgen::civic::BARN { 1900.0 } else { 1100.0 }) {
            plot_props(ctx, &mut sc, k);
        }
    }
    lattice_props(ctx, &mut sc);
    organic_props(ctx, &mut sc);
    for i in 0..sc.out.len() {
        out.push(sc.out[i]);
    }
}

fn town_near(ctx: &Ctx, cx: i32, cy: i32) -> bool {
    let x = ((cx as f64) + 0.5) * CHUNK;
    let y = ((cy as f64) + 0.5) * CHUNK;
    let gx = (x / OMT_F).floor() as i32;
    let gy = (y / OMT_F).floor() as i32;
    for j in -1..3 {
        for i in -1..3 {
            if ctx.lat.at(gx + i, gy + j) == KIND_STREET {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------- mesh and obstacles

// The height of the mesh at a node of the 100-unit grid, also outside the chunk (terrain.rs ground + bed, on the relief's own node).
fn node_height(ctx: &Ctx, i: i32, j: i32) -> f64 {
    let x = (i as f64) * 100.0;
    let y = (j as f64) * 100.0;
    let base = ctx.relief_node(i, j);
    let mut sum = 0.0;
    let mut weighted = 0.0;
    for k in 0..ctx.npads {
        let d = pad_distance(&ctx.pads[k], x, y);
        if d < 1.0 {
            let w = 1.0 - smooth(d);
            sum += w;
            weighted += w * ctx.pads[k][4];
        }
    }
    for k in 0..ctx.rpads.len() {
        let d = rpad_distance(&ctx.rpads[k], x, y, worldgen::terrain::BANK);
        if d < 1.0 {
            let w = 1.0 - smooth(d);
            sum += w;
            weighted += w * ctx.rpads[k][6];
        }
    }
    let mut h = base;
    if sum >= 1.0 {
        h = weighted / sum;
    } else if sum > 0.0 {
        h = weighted + (1.0 - sum) * base;
    }
    h + ctx.bed(x, y)
}

// The height of the mesh at a world point near the chunk.
fn height_at(ctx: &Ctx, hn: &[f32; 121], x: f64, y: f64) -> f64 {
    let lx = x - (ctx.cx as f64) * CHUNK;
    let ly = y - (ctx.cy as f64) * CHUNK;
    if lx >= 0.0 && lx <= CHUNK && ly >= 0.0 && ly <= CHUNK {
        return surf(hn, lx, ly);
    }
    let i = (x / 100.0).floor() as i32;
    let j = (y / 100.0).floor() as i32;
    let u = x / 100.0 - (i as f64);
    let v = y / 100.0 - (j as f64);
    if u + v <= 1.0 {
        let h00 = node_height(ctx, i, j);
        h00 + u * (node_height(ctx, i + 1, j) - h00) + v * (node_height(ctx, i, j + 1) - h00)
    } else {
        let h11 = node_height(ctx, i + 1, j + 1);
        h11 + (1.0 - u) * (node_height(ctx, i, j + 1) - h11) + (1.0 - v) * (node_height(ctx, i + 1, j) - h11)
    }
}

// A prop's own frame on the chunk: origin (chunk-local), `u` along it, `v` = u turned a quarter.
struct Local {
    x: f64,
    y: f64,
    ux: f64,
    uy: f64,
}

impl Local {
    fn at(&self, a: f64, c: f64, h: f64) -> Vec3 {
        pt(self.x + self.ux * a - self.uy * c, h, self.y + self.uy * a + self.ux * c)
    }

    // A box without a bottom.
    fn cuboid(&self, b: &mut Batch, a0: f64, a1: f64, c0: f64, c1: f64, h0: f64, h1: f64, col: Color) {
        let inside = self.at((a0 + a1) * 0.5, (c0 + c1) * 0.5, (h0 + h1) * 0.5);
        let p = [self.at(a0, c0, h0), self.at(a1, c0, h0), self.at(a1, c1, h0), self.at(a0, c1, h0), self.at(a0, c0, h1), self.at(a1, c0, h1), self.at(a1, c1, h1), self.at(a0, c1, h1)];
        quad_pts(b, p[4], p[5], p[6], p[7], inside, col);
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad_pts(b, p[i], p[j], p[j + 4], p[i + 4], inside, col);
        }
    }

    // A thin upright sheet along u at c, seen from both sides: from (a0, h0) to (a1, h1) with the ends at their own heights.
    fn sheet(&self, b: &mut Batch, a0: f64, a1: f64, c: f64, lo0: f64, hi0: f64, lo1: f64, hi1: f64, col: Color) {
        let p0 = self.at(a0, c, lo0);
        let p1 = self.at(a1, c, lo1);
        let p2 = self.at(a1, c, hi1);
        let p3 = self.at(a0, c, hi0);
        let mid = (a0 + a1) * 0.5;
        quad_pts(b, p0, p1, p2, p3, self.at(mid, c - 10.0, lo0), col);
        quad_pts(b, p0, p1, p2, p3, self.at(mid, c + 10.0, lo0), col);
    }
}

fn fence_height(kind: u8) -> f64 {
    if kind == PROP_PICKET {
        33.0
    } else if kind == PROP_HEDGE {
        34.0
    } else if kind == PROP_RAIL {
        30.0
    } else {
        44.0
    }
}

pub const PUMP_R: f64 = 9.0; // nothing else that stands in a town is as thick (cardrive::breaks)

// The radius of a round obstacle of a prop, 0 if it has none; and how high it stands.
fn post_of(kind: u8) -> (f64, f64) {
    if kind == PROP_LAMP {
        (5.0, 165.0)
    } else if kind == PROP_POLE {
        (6.0, 225.0)
    } else if kind == PROP_MAILBOX {
        (6.0, 40.0)
    } else if kind == PROP_BIN {
        (11.0, 36.0)
    } else if kind == PROP_HYDRANT {
        (7.0, 26.0)
    } else if kind == PROP_SIGN {
        (3.0, 90.0)
    } else if kind == PROP_PUMP {
        (PUMP_R, 48.0)
    } else if kind == PROP_WELL {
        (31.0, 66.0)
    } else if kind == PROP_TABLE {
        (30.0, 24.0)
    } else if kind == PROP_SHRUB {
        (11.0, 30.0)
    } else {
        (0.0, 0.0)
    }
}

fn boxed(p: &Prop, hu: f64, hv: f64, z0: f64, top: f64) -> Obstacle {
    let mut o = Obstacle::new(KIND_FENCE);
    o.x = p.x;
    o.y = p.y;
    o.ux = p.ux;
    o.uy = p.uy;
    o.hu = hu;
    o.hv = hv;
    o.z0 = z0;
    o.top = top;
    o
}

// What stops a walker or a car at a prop standing on ground of height g.
fn obstacle_of(p: &Prop, g: f64, obs: &mut Vec<Obstacle>) {
    if p.kind <= PROP_BOARD {
        obs.push(boxed(p, p.len * 0.5, p.wid * 0.5, g - 12.0, g + fence_height(p.kind)));
    } else if p.kind == PROP_SHED {
        obs.push(boxed(p, p.len * 0.5, p.wid * 0.5, g - 12.0, g + 96.0));
    } else if p.kind == PROP_BENCH {
        // along the seat: a bench on the verge faces the road, one in a garden lies along its wall
        let mut o = boxed(p, p.len * 0.5, p.wid * 0.5, g - 5.0, g + 30.0);
        if p.len <= 20.5 {
            o.ux = -p.uy;
            o.uy = p.ux;
            o.hu = 33.0;
            o.hv = 10.0;
        }
        obs.push(o);
    } else if p.kind == PROP_WASHING {
        for k in 0..2 {
            let a = if k == 0 { -0.5 * p.len } else { 0.5 * p.len };
            obs.push(Obstacle::circle(KIND_POLE, p.x + p.ux * a, p.y + p.uy * a, 4.0, g - 5.0, g + 64.0));
        }
    } else {
        let (r, h) = post_of(p.kind);
        if r > 0.0 {
            obs.push(Obstacle::circle(KIND_POLE, p.x, p.y, r, g - 5.0, g + h));
        }
    }
}

fn pick(pal: &Pal, cols: [u32; 4], k: u8) -> Color {
    pal.hex(cols[(k & 3) as usize])
}

fn draw_fence(b: &mut Batch, pal: &Pal, hn: &[f32; 121], l: &Local, p: &Prop) {
    let half = p.len * 0.5;
    let last = (p.tint & 128) != 0;
    let k = p.tint & 3;
    let g0 = surf(hn, l.x - l.ux * half, l.y - l.uy * half);
    let g1 = surf(hn, l.x + l.ux * half, l.y + l.uy * half);
    if p.kind == PROP_HEDGE {
        // a little higher or lower at each end, so that a long hedge is not a wall
        let j0 = (draw(p.seed, 1, 350) - 0.5) * 6.0;
        let j1 = (draw(p.seed, 2, 350) - 0.5) * 6.0;
        let col = pick(pal, [0x4f7a37, 0x456e33, 0x5b8440, 0x4a7536], (draw(p.seed, 3, 350) * 4.0) as u8);
        b.mat = MAT_FOLIAGE;
        let w = p.wid * 0.5;
        let w2 = w * 0.72;
        let h0 = g0 + 34.0 + j0;
        let h1 = g1 + 34.0 + j1;
        let inside = l.at(0.0, 0.0, (g0 + g1) * 0.5 + 16.0);
        for s in 0..2 {
            let sg = if s == 0 { -1.0 } else { 1.0 };
            let foot0 = l.at(-half, sg * w, g0 - 3.0);
            let foot1 = l.at(half, sg * w, g1 - 3.0);
            let mid0 = l.at(-half, sg * w, h0 - 8.0);
            let mid1 = l.at(half, sg * w, h1 - 8.0);
            let top0 = l.at(-half, sg * w2, h0);
            let top1 = l.at(half, sg * w2, h1);
            quad_pts(b, foot0, foot1, mid1, mid0, inside, col);
            quad_pts(b, mid0, mid1, top1, top0, inside, col);
        }
        quad_pts(b, l.at(-half, -w2, h0), l.at(half, -w2, h1), l.at(half, w2, h1), l.at(-half, w2, h0), inside, col);
        for e in 0..2 {
            if e == 1 && !last {
                continue;
            }
            let a = if e == 0 { -half } else { half };
            let g = if e == 0 { g0 } else { g1 };
            let h = if e == 0 { h0 } else { h1 };
            quad_pts(b, l.at(a, -w, g - 3.0), l.at(a, w, g - 3.0), l.at(a, w2, h), l.at(a, -w2, h), inside, col);
        }
        b.mat = MAT_PLAIN;
        return;
    }
    let col = if p.kind == PROP_PICKET {
        pick(pal, [0xeeeae0, 0xe3dcc8, 0xd9e0e2, 0xeeeae0], k)
    } else {
        pick(pal, [0x8a6a48, 0x74583c, 0x9a8268, 0x8a6a48], k)
    };
    b.mat = if p.kind == PROP_PICKET { MAT_PLAIN } else { MAT_WOOD };
    let h = fence_height(p.kind);
    // two neighbours' fences may stand in one line or share a corner: one of another colour or kind is a little thinner and lower
    let thin = [0.0, 0.2, 0.4, 0.0][k as usize] + if p.kind == PROP_PICKET { 0.1 } else { 0.0 };
    // posts at the start, and at the end of a line
    for e in 0..2 {
        if e == 1 && !last {
            continue;
        }
        let a = if e == 0 { -half } else { half - 6.0 };
        let g = if e == 0 { g0 } else { g1 };
        l.cuboid(b, a + thin, a + 6.0 - thin, thin - 3.0, 3.0 - thin, g - 3.0, g + h + 3.0 - thin, col);
    }
    if p.kind == PROP_PICKET {
        for r in 0..2 {
            let y = if r == 0 { 8.0 } else { 23.0 };
            l.sheet(b, -half, half, thin, g0 + y, g0 + y + 4.0, g1 + y, g1 + y + 4.0, col);
        }
        let n = ((p.len / 13.0) as i32).max(1);
        let step = p.len / (n as f64);
        for i in 0..n {
            let a = -half + ((i as f64) + 0.5) * step;
            let g = g0 + (g1 - g0) * ((a + half) / p.len);
            // a slat with a pointed top, from both sides
            let p0 = l.at(a - 3.5, 1.5, g + 2.0);
            let p1 = l.at(a + 3.5, 1.5, g + 2.0);
            let p2 = l.at(a + 3.5, 1.5, g + h - 5.0);
            let p3 = l.at(a - 3.5, 1.5, g + h - 5.0);
            let tip = l.at(a, 1.5, g + h);
            for s in 0..2 {
                let inside = l.at(a, if s == 0 { -10.0 } else { 12.0 }, g + 10.0);
                quad_pts(b, p0, p1, p2, p3, inside, col);
                tri_pts(b, p3, p2, tip, inside, col);
            }
        }
    } else if p.kind == PROP_RAIL {
        for r in 0..2 {
            let y = if r == 0 { 10.0 } else { 23.0 };
            l.sheet(b, -half, half, thin, g0 + y, g0 + y + 5.0, g1 + y, g1 + y + 5.0, col);
        }
    } else {
        l.sheet(b, -half, half, thin, g0 - 3.0, g0 + h - 3.0, g1 - 3.0, g1 + h - 3.0, col);
        l.sheet(b, -half, half, 2.0 + thin, g0 + h - 3.0, g0 + h + 1.0, g1 + h - 3.0, g1 + h + 1.0, col.scaled(0.8));
    }
    b.mat = MAT_PLAIN;
}

// The wire from one pole to the next: two of them, hanging a little in the middle.
fn draw_wire(b: &mut Batch, pal: &Pal, ctx: &Ctx, hn: &[f32; 121], l: &Local, p: &Prop) {
    let h0 = height_at(ctx, hn, p.x, p.y) + 214.0;
    let h1 = height_at(ctx, hn, p.x + p.ux * p.len, p.y + p.uy * p.len) + 214.0;
    let col = pal.hex(0x2a2a2c);
    b.mat = MAT_PLAIN;
    for w in 0..2 {
        let c = if w == 0 { -20.0 } else { 20.0 };
        for i in 0..4 {
            let s = (i as f64) * 0.25;
            let t = s + 0.25;
            let ys = h0 + (h1 - h0) * s - 14.0 * 4.0 * s * (1.0 - s);
            let yt = h0 + (h1 - h0) * t - 14.0 * 4.0 * t * (1.0 - t);
            l.sheet(b, p.len * s, p.len * t, c, ys, ys + p.wid, yt, yt + p.wid, col);
        }
    }
}

// A path or a drive laid on the mesh, just above the ground.
// `far`: in a chunk drawn from afar, where a field's rows have the crop's colour (the plants are not drawn there).
fn draw_strip(b: &mut Batch, pal: &Pal, hn: &[f32; 121], l: &Local, p: &Prop, far: bool) {
    let half = p.len * 0.5;
    // The narrow parts of a yard beside a chunk's edge (`area`) reach over their neighbours and past a cut end: every part is clipped
    // to its chunk, which would otherwise leave teeth of grass along a slanting edge. One colour at one height, so no overlap shows.
    let narrow = p.kind == PROP_YARD && p.wid < 12.5;
    let w = if narrow { p.wid * 1.5 } else { p.wid * 0.5 };
    let past = |end: f64| {
        let (x, y) = (l.x + l.ux * end, l.y + l.uy * end);
        if narrow && (x < 0.5 || x > 999.5 || y < 0.5 || y > 999.5) { w } else { 0.0 }
    };
    let (back, ahead) = (past(-half), past(half));
    let mut poly: Vec<(f64, f64)> = Vec::new();
    for k in 0..4 {
        let a = if k == 0 || k == 3 { -half - back } else { half + ahead };
        let c = if k < 2 { -w } else { w };
        poly.push((l.x + l.ux * a - l.uy * c, l.y + l.uy * a + l.ux * c));
    }
    let (mat, hex, lift) = if p.kind == PROP_DRIVE {
        (MAT_CONCRETE, 0x9d9a94, 1.6)
    } else if p.kind == PROP_PATH {
        (MAT_CONCRETE, 0xc4bba9, 2.0)
    } else if p.kind == PROP_SLAB {
        (MAT_CONCRETE, 0xb9ab96, 1.8)
    } else if p.kind == PROP_YARD {
        (MAT_DIRT, 0x9b8a6c, 1.5)
    } else if p.kind == PROP_FURROW && far {
        (MAT_DIRT, CROPS[(p.tint % 3) as usize].0, 1.4)
    } else {
        (MAT_DIRT, 0x6e5238, 1.4)
    };
    b.mat = mat;
    let mut none: Vec<u8> = Vec::new();
    road_poly(b, hn, &mut none, &poly, lift, pal.hex(hex), false);
    if p.kind == PROP_PATH {
        path_joints(b, pal, hn, l, p, lift);
    }
    if (p.tint & 128) != 0 && p.kind != PROP_FURROW {
        apron(b, pal, hn, l, p, lift, hex);
    }
    b.mat = MAT_PLAIN;
}

// The joints between the slabs of a path: thin, a little darker than the slabs.
fn path_joints(b: &mut Batch, pal: &Pal, hn: &[f32; 121], l: &Local, p: &Prop, lift: f64) {
    let half = p.len * 0.5;
    let w = p.wid * 0.5;
    let col = pal.hex(0x968e80);
    let mut none: Vec<u8> = Vec::new();
    let mut a = -half + SLAB;
    while a < half - 12.0 {
        let mut poly: Vec<(f64, f64)> = Vec::new();
        for k in 0..4 {
            let e = if k == 0 || k == 3 { -0.6 } else { 0.6 };
            let c = if k < 2 { -w } else { w };
            poly.push((l.x + l.ux * (a + e) - l.uy * c, l.y + l.uy * (a + e) + l.ux * c));
        }
        road_poly(b, hn, &mut none, &poly, lift + 0.08, col, false);
        a += SLAB;
    }
}

// Where a path or a drive meets the street (at its end along u): it ramps up over the gravel onto the pavement, and a drive goes on
// across the pavement to the road, wider there.
fn apron(b: &mut Batch, pal: &Pal, hn: &[f32; 121], l: &Local, p: &Prop, lift: f64, hex: u32) {
    let top = 0.25 + if (p.tint & 64) != 0 { 7.0 } else { 3.0 };
    let drive = p.kind == PROP_DRIVE;
    let end = p.len * 0.5;
    let w = p.wid * 0.5;
    let flare = if drive { 10.0 } else { 0.0 };
    let col = pal.hex(hex);
    let mut none: Vec<u8> = Vec::new();
    for part in 0..2 {
        if part == 1 && !drive {
            break;
        }
        let a0 = if part == 0 { end - RAMP } else { end };
        let a1 = if part == 0 { end } else { end + 24.0 };
        let w0 = if part == 0 { w } else { w + flare };
        let w1 = w + flare + if part == 0 { 0.0 } else { 4.0 };
        let corners = [(a0, -w0), (a1, -w1), (a1, w1), (a0, w0)];
        let mut poly: Vec<(f64, f64)> = Vec::new();
        for k in 0..4 {
            let (a, c) = corners[k];
            poly.push((l.x + l.ux * a - l.uy * c, l.y + l.uy * a + l.ux * c));
        }
        let from = if part == 0 { lift } else { top };
        let slope = if part == 0 { (top - lift) / RAMP } else { 0.0 };
        road_slope(b, hn, &mut none, &poly, from, l.ux * slope, l.uy * slope, l.x + l.ux * a0, l.y + l.uy * a0, col, false);
    }
}

// The colour of a shed's walls.
pub(crate) fn shed_wall(pal: &Pal, tint: u8) -> Color {
    pick(pal, [0x8c6b4a, 0x6f8468, 0x9a5b48, 0x8c6b4a], tint)
}

// `front`: with its door and window; `walls` false: only the roof and the gables (the rest is an open one's: sites.rs).
fn draw_shed(b: &mut Batch, pal: &Pal, l: &Local, p: &Prop, g: f64, front: bool, walls: bool) {
    let hu = p.len * 0.5;
    let hv = p.wid * 0.5;
    let wall = shed_wall(pal, p.tint);
    let roof = pick(pal, [0x55585c, 0x6a4438, 0x49505a, 0x55585c], p.tint);
    let top = g + 68.0;
    let ridge = g + 94.0;
    b.mat = MAT_SIDING;
    if walls {
        l.cuboid(b, -hu, hu, -hv, hv, g - 10.0, top, wall);
    }
    let inside = l.at(0.0, 0.0, top);
    for e in 0..2 {
        let a = if e == 0 { -hu } else { hu };
        tri_pts(b, l.at(a, -hv, top), l.at(a, hv, top), l.at(a, 0.0, ridge), inside, wall);
    }
    b.mat = MAT_SHINGLE;
    for s in 0..2 {
        let c = if s == 0 { -hv - 7.0 } else { hv + 7.0 };
        quad_pts(b, l.at(-hu - 6.0, c, top - 4.0), l.at(hu + 6.0, c, top - 4.0), l.at(hu + 6.0, 0.0, ridge + 4.0), l.at(-hu - 6.0, 0.0, ridge + 4.0), l.at(0.0, 0.0, g), roof);
    }
    if front {
        // a door and a little window on the side towards the house (+v)
        b.mat = MAT_WOOD;
        l.sheet(b, -30.0, -2.0, hv + 1.0, g, g + 56.0, g, g + 56.0, wall.scaled(0.65));
        b.mat = MAT_GLASS;
        l.sheet(b, 10.0, 32.0, hv + 1.0, g + 30.0, g + 50.0, g + 30.0, g + 50.0, pal.glass);
    }
    b.mat = MAT_PLAIN;
}

fn draw_washing(b: &mut Batch, pal: &Pal, l: &Local, p: &Prop, hn: &[f32; 121]) {
    let half = p.len * 0.5;
    let g0 = surf(hn, l.x - l.ux * half, l.y - l.uy * half);
    let g1 = surf(hn, l.x + l.ux * half, l.y + l.uy * half);
    let post = pal.hex(0x9a9ca0);
    b.mat = MAT_PLAIN;
    for e in 0..2 {
        let a = if e == 0 { -half } else { half };
        let y = if e == 0 { g0 } else { g1 };
        l.cuboid(b, a - 2.5, a + 2.5, -2.5, 2.5, y - 4.0, y + 62.0, post);
        l.cuboid(b, a - 2.0, a + 2.0, -13.0, 13.0, y + 59.0, y + 62.0, post);
    }
    l.sheet(b, -half, half, 0.0, g0 + 59.0, g0 + 60.2, g1 + 59.0, g1 + 60.2, pal.hex(0xd8d8d4));
    // what hangs there
    let n = 3 + (draw(p.seed, 1, 351) * 3.0) as i32;
    let step = (p.len - 16.0) / (n as f64);
    for i in 0..n {
        let a = -half + 8.0 + (i as f64) * step + 2.0;
        let w = step * (0.6 + 0.3 * draw(p.seed, i, 352));
        let drop = 14.0 + 22.0 * draw(p.seed, i, 353);
        let col = pal.hex([0xe9e6de, 0x5f83ad, 0xc95d4f, 0xe0b94e, 0x7ea36c, 0x3f4650][((draw(p.seed, i, 354) * 6.0) as usize).min(5)]);
        // (from the line's lower edge: it slopes with the ground)
        let (h0, h1) = (g0 + 59.0 + (g1 - g0) * (a + half) / p.len, g0 + 59.0 + (g1 - g0) * (a + w + half) / p.len);
        l.sheet(b, a, a + w, 0.0, h0 - drop, h0, h1 - drop, h1, col);
    }
}

fn draw_veg(b: &mut Batch, pal: &Pal, hn: &[f32; 121], l: &Local, p: &Prop) {
    let hu = p.len * 0.5;
    let hv = p.wid * 0.5;
    b.mat = MAT_FOLIAGE;
    for r in 0..3 {
        let c = -hv + 18.0 + (r as f64) * (hv - 18.0);
        let kind = ((draw(p.seed, r, 355) * 4.0) as usize).min(3);
        let col = pal.hex([0x5f9440, 0x7ca64a, 0x41703a, 0x94a85a][kind]);
        let size = [9.0, 7.0, 11.0, 6.0][kind];
        let n = 8;
        for i in 0..n {
            let a = -hu + 12.0 + (i as f64) * ((p.len - 24.0) / ((n - 1) as f64));
            let x = l.x + l.ux * a - l.uy * c;
            let y = l.y + l.uy * a + l.ux * c;
            let h = surf(hn, x, y);
            let s = size * (0.8 + 0.4 * draw(p.seed, r * 11 + i, 356));
            blob(b, x, y, h + s * 0.6, s, s * 1.1, s, 5, (p.seed as u32).wrapping_add((r * 11 + i) as u32), col);
        }
    }
    b.mat = MAT_PLAIN;
}

// A row of a field: a plant every 22 units, each three faces up to a point.
fn draw_crop(b: &mut Batch, pal: &Pal, hn: &[f32; 121], l: &Local, p: &Prop) {
    let (hex, high) = CROPS[(p.tint % 3) as usize];
    b.mat = MAT_FOLIAGE;
    let n = (p.len / 22.0) as i32;
    for i in 0..n {
        let a = -p.len * 0.5 + 11.0 + (i as f64) * 22.0;
        let (x, y) = (l.x + l.ux * a, l.y + l.uy * a);
        let g = surf(hn, x, y);
        let h = high * (0.8 + 0.4 * draw(p.seed, i, 363));
        let turn = draw(p.seed, i, 364) * 2.0;
        let col = pal.hex(hex).scaled((0.9 + 0.2 * draw(p.seed, i, 365)) as f32);
        let at = |k: i32| {
            let t = turn + (k as f64) * 2.0943951;
            pt(x + 9.0 * js_cos(t), g, y + 9.0 * js_sin(t))
        };
        for k in 0..3 {
            tri_pts(b, at(k), at(k + 1), pt(x, g + h, y), pt(x, g + h * 0.3, y), col);
        }
    }
    b.mat = MAT_PLAIN;
}

fn draw_flowers(b: &mut Batch, pal: &Pal, hn: &[f32; 121], l: &Local, p: &Prop) {
    let n = ((p.len / 19.0) as i32).max(2);
    let bloom = pal.hex([0xe0394f, 0xf0b428, 0x9d5fd0, 0xf27ea0][(p.tint & 3) as usize]);
    b.mat = MAT_FOLIAGE;
    for i in 0..n {
        let a = -p.len * 0.5 + ((i as f64) + 0.5) * p.len / (n as f64);
        let x = l.x + l.ux * a;
        let y = l.y + l.uy * a;
        let h = surf(hn, x, y);
        blob(b, x, y, h + 4.0, 9.0, 6.0, 8.0, 5, (p.seed as u32).wrapping_add(i as u32), pal.hex(0x5a8c3c));
        for j in 0..3 {
            let dx = (draw(p.seed, i * 3 + j, 357) - 0.5) * 14.0;
            let dy = (draw(p.seed, i * 3 + j, 358) - 0.5) * 8.0;
            blob(b, x + dx, y + dy, h + 9.0 + 4.0 * draw(p.seed, i * 3 + j, 359), 3.8, 3.0, 3.8, 4, (i * 3 + j) as u32, bloom);
        }
    }
    b.mat = MAT_PLAIN;
}

// A round bush: two rings and a top (shapes.rs blob has one ring, which up close reads as a gem).
fn bush(b: &mut Batch, x: f64, y: f64, g: f64, r: f64, seed: u32, col: Color) {
    let top = pt(x, g + r * 1.5, y);
    let inside = pt(x, g + r * 0.6, y);
    let mut lo = [inside; BUSH_SIDES];
    let mut hi = [inside; BUSH_SIDES];
    for k in 0..BUSH_SIDES {
        let an = (k as f64) * 6.283185307179586 / (BUSH_SIDES as f64);
        let cs = cos(an as f32) as f64;
        let sn = sin(an as f32) as f64;
        let j = r * (1.0 + 0.16 * jit(seed, k as u32));
        lo[k] = pt(x + cs * j, g + r * 0.45, y + sn * j);
        hi[k] = pt(x + cs * j * 0.72, g + r * 1.15, y + sn * j * 0.72);
    }
    let dark = col.scaled(0.82);
    for k in 0..BUSH_SIDES {
        let k1 = (k + 1) % BUSH_SIDES;
        let foot = pt(x, g - 1.0, y);
        tri_pts(b, lo[k], lo[k1], foot, inside, dark);
        quad_pts(b, lo[k], lo[k1], hi[k1], hi[k], inside, col);
        tri_pts(b, hi[k], hi[k1], top, inside, col.scaled(1.1));
    }
}

fn draw_shrub(b: &mut Batch, pal: &Pal, l: &Local, p: &Prop, g: f64) {
    let col = pick(pal, [0x4f7f36, 0x5d8c3c, 0x3f6d34, 0x77903f], p.tint);
    let s = 14.0 + 8.0 * draw(p.seed, p.x.floor() as i32, 360);
    b.mat = MAT_FOLIAGE;
    bush(b, l.x, l.y, g, s, p.seed as u32, col);
    bush(b, l.x + l.ux * s * 0.9, l.y + l.uy * s * 0.9, g, s * 0.66, (p.seed as u32).wrapping_add(9), col.scaled(1.08));
    b.mat = MAT_PLAIN;
}

// A round table with a chair on each side of it, along `u`.
fn draw_table(b: &mut Batch, pal: &Pal, l: &Local, p: &Prop, g: f64) {
    let wood = pick(pal, [0x9a7448, 0xe4e0d6, 0x5d6468, 0x9a7448], p.tint);
    b.mat = MAT_WOOD;
    prism(b, l.x, l.y, g, 3.0, 22.0, 5, false, wood);
    prism(b, l.x, l.y, g + 22.0, 20.0, 3.0, 8, true, wood);
    for e in 0..2 {
        let sg = if e == 0 { -1.0 } else { 1.0 };
        l.cuboid(b, sg * 25.0 - 8.0, sg * 25.0 + 8.0, -8.0, 8.0, g + 12.0, g + 15.0, wood);
        l.cuboid(b, sg * 33.0 - 1.5, sg * 33.0 + 1.5, -8.0, 8.0, g + 15.0, g + 31.0, wood);
        for k in 0..4 {
            let a = sg * 25.0 + if k & 1 == 0 { -7.0 } else { 5.0 };
            let c = if k & 2 == 0 { -7.0 } else { 5.0 };
            l.cuboid(b, a, a + 2.0, c, c + 2.0, g - 1.0, g + 12.0, wood);
        }
    }
    b.mat = MAT_PLAIN;
}

fn draw_thing(b: &mut Batch, pal: &Pal, l: &Local, p: &Prop, g: f64) {
    if p.kind == PROP_PUMP || p.kind == PROP_WELL {
        let fr = crate::town::Frame { x: l.x, y: l.y, fx: l.uy, fy: -l.ux };
        if p.kind == PROP_WELL {
            crate::waterpoints::well(b, pal, &fr, g, p.tint == 0);
        } else {
            crate::waterpoints::pump(b, pal, &fr, g, p.tint == 0);
        }
    } else if p.kind == PROP_LAMP {
        // u points at the road: the arm reaches over it
        let metal = pal.hex(0x3d4448);
        b.mat = MAT_ENAMEL;
        prism(b, l.x, l.y, g - 4.0, 3.2, 164.0, 5, true, metal);
        prism(b, l.x, l.y, g - 4.0, 6.0, 16.0, 5, true, metal);
        l.cuboid(b, 0.0, 30.0, -2.0, 2.0, g + 156.0, g + 160.0, metal);
        l.cuboid(b, 22.0, 40.0, -7.0, 7.0, g + 153.0, g + 159.0, metal);
        b.mat = MAT_LAMP | MAT_LIT; // by day as before
        l.cuboid(b, 24.0, 38.0, -5.0, 5.0, g + 150.0, g + 153.0, pal.hex(0xffe9b0));
    } else if p.kind == PROP_POLE {
        let wood = pal.hex(0x6b5138);
        b.mat = MAT_WOOD;
        prism(b, l.x, l.y, g - 6.0, 5.0, 232.0, 6, true, wood);
        l.cuboid(b, -3.0, 3.0, -26.0, 26.0, g + 208.0, g + 214.0, wood);
        b.mat = MAT_PLAIN;
        for s in 0..2 {
            let c = if s == 0 { -20.0 } else { 20.0 };
            l.cuboid(b, -2.0, 2.0, c - 2.0, c + 2.0, g + 214.0, g + 219.0, pal.hex(0x9bb4ae));
        }
    } else if p.kind == PROP_MAILBOX {
        let col = pick(pal, [0x2f5d8c, 0xa9382f, 0x33383d, 0x2f5d8c], p.tint);
        b.mat = MAT_WOOD;
        l.cuboid(b, -2.0, 2.0, -2.0, 2.0, g - 3.0, g + 26.0, pal.trunk);
        b.mat = MAT_ENAMEL;
        l.cuboid(b, -6.0, 6.0, -9.0, 9.0, g + 26.0, g + 37.0, col);
        l.cuboid(b, 6.0, 7.5, -2.0, 3.0, g + 33.0, g + 42.0, pal.sock);
    } else if p.kind == PROP_BIN {
        let col = pick(pal, [0x3c4a41, 0x2e3a52, 0x4b4f55, 0x3c4a41], p.tint);
        b.mat = MAT_ENAMEL;
        l.cuboid(b, -10.0, 10.0, -10.0, 10.0, g - 1.0, g + 32.0, col);
        l.cuboid(b, -11.0, 11.0, -11.0, 11.0, g + 32.0, g + 36.0, col.scaled(0.75));
    } else if p.kind == PROP_HYDRANT {
        let red = pal.hex(0xb53a2c);
        b.mat = MAT_ENAMEL;
        prism(b, l.x, l.y, g - 2.0, 6.5, 22.0, 6, false, red);
        prism(b, l.x, l.y, g + 20.0, 8.0, 3.0, 6, true, red);
        prism(b, l.x, l.y, g + 23.0, 4.0, 4.0, 6, true, red);
        l.cuboid(b, -3.0, 3.0, -10.0, 10.0, g + 9.0, g + 15.0, red);
    } else if p.kind == PROP_SIGN && p.tint >= STOP {
        crate::townsign::road_sign(b, pal, l.x, l.y, g, l.ux, l.uy, p.tint, p.x, p.y);
    } else if p.kind == PROP_SIGN {
        let metal = pal.hex(0x8d9296);
        b.mat = MAT_PLAIN;
        prism(b, l.x, l.y, g - 4.0, 1.8, if p.tint == 0 { 94.0 } else { 76.0 }, 4, true, metal);
        if p.tint == 0 {
            // two name plates, one along each street
            let green = pal.hex(0x2e6b4a);
            let white = pal.marker;
            l.cuboid(b, -26.0, 26.0, -1.0, 1.0, g + 80.0, g + 90.0, green);
            l.cuboid(b, -20.0, 20.0, -1.4, 1.4, g + 84.0, g + 86.0, white);
            l.cuboid(b, -1.0, 1.0, -26.0, 26.0, g + 90.0, g + 100.0, green);
            l.cuboid(b, -1.4, 1.4, -20.0, 20.0, g + 94.0, g + 96.0, white);
        } else if p.tint == 1 {
            // a speed limit: a white plate with a red rim
            l.cuboid(b, -1.0, 1.0, -13.0, 13.0, g + 58.0, g + 86.0, pal.hex(0xb8342a));
            l.cuboid(b, -1.5, 1.5, -9.0, 9.0, g + 62.0, g + 82.0, pal.marker);
        } else {
            // a stop or a warning: a yellow plate
            l.cuboid(b, -1.0, 1.0, -13.0, 13.0, g + 60.0, g + 84.0, pal.hex(0xe0b12c));
            l.cuboid(b, -1.5, 1.5, -2.5, 2.5, g + 65.0, g + 79.0, pal.hex(0x2a2a2c));
        }
    } else if p.kind == PROP_BENCH {
        // the seat runs along s, the back is at -t: a garden bench lies along u with its back to the wall (-v), a street bench faces u
        let street = p.len <= 20.5;
        let q = if street { Local { x: l.x, y: l.y, ux: l.uy, uy: -l.ux } } else { Local { x: l.x, y: l.y, ux: l.ux, uy: l.uy } };
        let wood = pick(pal, [0x8a6440, 0x6e5236, 0x4f6a52, 0x8a6440], p.tint);
        let iron = pal.hex(0x34373a);
        b.mat = MAT_WOOD;
        q.cuboid(b, -32.0, 32.0, -7.0, 9.0, g + 15.0, g + 18.0, wood);
        q.cuboid(b, -32.0, 32.0, -10.0, -7.0, g + 22.0, g + 34.0, wood);
        b.mat = MAT_PLAIN;
        for s in 0..2 {
            let a = if s == 0 { -28.0 } else { 25.0 };
            // (the posts of the back stand behind its board, not in it)
            q.cuboid(b, a, a + 3.0, -11.0, 7.0, g - 1.0, g + 15.0, iron);
            q.cuboid(b, a, a + 3.0, -11.0, -8.0, g + 15.0, g + 30.0, iron);
        }
    }
    b.mat = MAT_PLAIN;
}

// One prop into a detailed chunk's batch: all but a wire (it hangs to the next pole) and the porch (town.rs draws it).
fn draw_prop(b: &mut Batch, pal: &Pal, hn: &[f32; 121], l: &Local, p: &Prop, g: f64) {
    if p.kind <= PROP_BOARD {
        draw_fence(b, pal, hn, l, p);
    } else if p.kind == PROP_PATH || p.kind == PROP_DRIVE || p.kind == PROP_SLAB || p.kind == PROP_SOIL || p.kind == PROP_YARD || p.kind == PROP_FURROW {
        draw_strip(b, pal, hn, l, p, false);
    } else if p.kind == PROP_CROP {
        draw_crop(b, pal, hn, l, p);
    } else if p.kind == PROP_SHED {
        draw_shed(b, pal, l, p, g, true, true);
    } else if p.kind == PROP_WASHING {
        draw_washing(b, pal, l, p, hn);
    } else if p.kind == PROP_VEG {
        draw_veg(b, pal, hn, l, p);
    } else if p.kind == PROP_FLOWERS {
        draw_flowers(b, pal, hn, l, p);
    } else if p.kind == PROP_SHRUB {
        draw_shrub(b, pal, l, p, g);
    } else if p.kind == PROP_TABLE {
        draw_table(b, pal, l, p, g);
    } else {
        draw_thing(b, pal, l, p, g);
    }
}

// The dressing a line of an edit file places, as it is drawn in the chunk (cx, cy) it stands in (for the pointer's ghost). False for
// what is not dressing.
pub fn draw_placed(b: &mut Batch, pal: &Pal, hn: &[f32; 121], place: &Place, cx: i32, cy: i32) -> bool {
    let p = match placed_prop(place) {
        Some(p) => p,
        None => return false,
    };
    let l = Local { x: p.x - (cx as f64) * CHUNK, y: p.y - (cy as f64) * CHUNK, ux: p.ux, uy: p.uy };
    draw_prop(b, pal, hn, &l, &p, surf(hn, l.x, l.y));
    b.mat = MAT_PLAIN;
    true
}

// A shed where houses can be walked into: with its room, or with the front it will then have. None if the ground under it is too steep for
// a floor; then it shows no door at all.
fn open_shed(b: &mut Batch, pal: &Pal, hn: &[f32; 121], l: &Local, p: &Prop, g: f64, ask: &Ask, moved: &mut Moved, open: &mut Vec<HouseWalk>) -> Option<HouseSpec> {
    let ground = |a: f64, c: f64| surf(hn, l.x + l.ux * a - l.uy * c, l.y + l.uy * a + l.ux * c);
    let (hu, hv) = (p.len * 0.5, p.wid * 0.5);
    let mut high = g;
    for k in 0..4 {
        high = high.max(ground(if k & 1 == 0 { -hu } else { hu }, if k & 2 == 0 { -hv } else { hv }));
    }
    let spec = sites::shed_spec(p.x, p.y, -p.uy, p.ux, p.len, p.wid, g, high, p.tint);
    let mut roomy = false;
    if let Some(s) = &spec {
        roomy = sites::add_shed(b, pal, p.x - l.x, p.y - l.y, s, g, ground(-22.0, hv + 40.0), ask, open);
        if !roomy {
            moved.sheds.push(*s);
        }
    }
    draw_shed(b, pal, l, p, g, false, !roomy);
    spec
}

// The props of the chunk drawn into its batch, and what of them stops people and cars. `detail` false (a chunk hundreds of metres
// away, where a fence is a pixel high): only the sheds, plainly, so that nothing big turns up on the way there.
pub fn add_props(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, keep: &mut Vec<[f64; 6]>, cx: i32, cy: i32, detail: bool) {
    let mut moved = Moved::new();
    add_props_lit(b, ctx, pal, hn, obs, keep, &mut Vec::new(), &mut moved, cx, cy, detail, &Ask { houses: false, inner: false, plans: &Vec::new(), doors: &Doors::none() }, &mut Vec::new(), &mut Vec::new());
    for i in 0..moved.placed.len() {
        obs.push(moved.placed[i]);
    }
}

// What an edit file changed in a chunk's obstacles, for the bushes: an edit changes only what it names, so they are judged with what
// was removed still in the way (`gone`) and without what was placed (`placed`, to be added to the chunk's obstacles after them).
// Both are empty without edits.
pub struct Moved {
    pub gone: Vec<Obstacle>,
    pub placed: Vec<Obstacle>,
    pub sheds: Vec<HouseSpec>, // not an edit: the sheds drawn closed that could have a room
}

impl Moved {
    pub fn new() -> Moved {
        Moved { gone: Vec::new(), placed: Vec::new(), sheds: Vec::new() }
    }
}

// As add_props, and the lamps of the chunk listed: the street lamps and, by the front doors, the porch lamps. The far variant lists them
// too, so that a town twinkles from the air.
pub fn add_props_lit(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, keep: &mut Vec<[f64; 6]>, lamps: &mut Vec<Lamp>, moved: &mut Moved, cx: i32, cy: i32, detail: bool, ask: &Ask, open: &mut Vec<HouseWalk>, screens: &mut Vec<crate::screens::Screen>) {
    let mut props: Vec<Prop> = Vec::new();
    let mut gone: Vec<Prop> = Vec::new();
    let first_placed = list_edited(ctx, cx, cy, &mut props, &mut gone);
    let ox = (cx as f64) * CHUNK;
    let oy = (cy as f64) * CHUNK;
    for i in 0..props.len() {
        let p = props[i];
        let l = Local { x: p.x - ox, y: p.y - oy, ux: p.ux, uy: p.uy };
        let g = surf(hn, l.x, l.y);
        if p.kind == PROP_LAMP {
            lamps.push([p.x + p.ux * 31.0, p.y + p.uy * 31.0, g + 148.0, LAMP_STREET]);
        } else if p.kind == PROP_PORCH && p.len > 24.0 {
            // the porch runs from the door outwards: its lamp is on the wall beside the frame
            let back = 0.5 * p.len - 6.0;
            let x = p.x - p.ux * back - p.uy * 29.0;
            let y = p.y - p.uy * back + p.ux * 29.0;
            if nightlights::porch_on(x, y) {
                lamps.push([x, y, g + 78.0, LAMP_PORCH]);
            }
        }
        if !detail {
            if p.kind == PROP_SHED {
                draw_shed(b, pal, &l, &p, g, false, true);
            } else if p.kind == PROP_YARD || p.kind == PROP_FURROW {
                draw_strip(b, pal, hn, &l, &p, true);
            }
            continue;
        }
        if p.kind == PROP_PATH || p.kind == PROP_DRIVE || p.kind == PROP_SLAB || p.kind == PROP_SOIL || p.kind == PROP_PORCH || p.kind == PROP_PUMP || p.kind == PROP_WELL || p.kind == PROP_YARD || p.kind == PROP_FURROW {
            keep.push([p.x, p.y, p.ux, p.uy, p.len * 0.5, p.wid * 0.5]);
        }
        if p.kind == PROP_PORCH {
            continue;
        }
        let mut shed: Option<HouseSpec> = None;
        if p.kind == PROP_WIRE {
            draw_wire(b, pal, ctx, hn, &l, &p);
        } else if p.kind == PROP_SHED && ask.houses {
            // the towns' own stand with their backs to the garden, the door at the fence: one that opens is turned round
            let way = if i < first_placed { -1.0 } else { 1.0 };
            let mut q = p;
            q.ux = p.ux * way;
            q.uy = p.uy * way;
            shed = open_shed(b, pal, hn, &Local { x: l.x, y: l.y, ux: q.ux, uy: q.uy }, &q, g, ask, moved, open);
        } else {
            let first = b.colors.len();
            draw_prop(b, pal, hn, &l, &p, g);
            if p.kind == PROP_SIGN || p.kind == PROP_WELL || p.kind == PROP_WASHING {
                crate::screens::collect(b, first, ox, oy, None, screens);
            }
        }
        let list = if i < first_placed { &mut *obs } else { &mut moved.placed };
        let from = list.len();
        obstacle_of(&p, g, list);
        for k in from..list.len() {
            list[k].prop = true;
        }
        if let Some(s) = shed {
            let last = list.len() - 1;
            sites::name(&mut list[last], &s);
        }
    }
    // the ground a removed path, drive, bed or porch covered stays as bare as it was, and nothing grows where a removed fence stood
    if detail {
        for i in 0..gone.len() {
            let p = gone[i];
            if p.kind == PROP_PATH || p.kind == PROP_DRIVE || p.kind == PROP_SLAB || p.kind == PROP_SOIL || p.kind == PROP_PORCH || p.kind == PROP_YARD || p.kind == PROP_FURROW {
                keep.push([p.x, p.y, p.ux, p.uy, p.len * 0.5, p.wid * 0.5]);
            }
            obstacle_of(&p, surf(hn, p.x - ox, p.y - oy), &mut moved.gone);
        }
    }
    b.mat = MAT_PLAIN;
}
