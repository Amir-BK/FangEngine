// town - the road lattice of a chunk (asphalt, kerbs, centre dashes, junction squares draped on the ground) and the simple box
// buildings on the lots beside the roads (walls, plinth, gable or flat roof, door and windows, colours by hash from the palette).

use fang::batch::{Batch, GRAIN_NONE, MAT_PLAIN};
use crate::mats::{MAT_ASPHALT, MAT_BRICK, MAT_CONCRETE, MAT_DIRT, MAT_GLASS, MAT_INDOOR, MAT_KERB, MAT_LIT, MAT_PAINT, MAT_PLASTER, MAT_SHINGLE, MAT_SIDING, MAT_STREET, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::edits::{self, Edits};
use worldgen::furnish::{Piece, REMOVED};
use worldgen::hash::{hash2, Seed};
use worldgen::houseplan::HousePlan;
use worldgen::organic::{band_of, OLot, PAVED, STREET};
use worldgen::rng::MixRng;
use worldgen::roads::{dir_x, dir_y, Lot, KERB_W, OMT, ROAD_HALF, ROAD_HW, SETBACK, WN};
use worldgen::terrain::Ctx;

use crate::chunk::LIFT_N;
use crate::doors::{Doors, BRASS, FRONT_HALF};
use crate::furniture::{self, add_piece, Place};
use crate::roomuse;
use crate::gfx::Pal;
use crate::housewalk::{self, HouseWalk, PlanSlot, DOOR_H, GROUND_UP};
use crate::interior;
use crate::nightlights;
use crate::paving::Paving;
use crate::obstacle::{Obstacle, KIND_BOX, RIDGE_NONE, RIDGE_U, RIDGE_V};
use crate::roompaint;
use crate::shapes::{pt, quad_pts, tri_pts};
use crate::sites;
use crate::street;
use crate::walls;

pub(crate) const HALF: f64 = ROAD_HALF; // half of the road with its pavements
pub(crate) const CURB_IN: f64 = ROAD_HW;
pub(crate) const LIFT_ASPHALT: f64 = 5.0;
pub(crate) const LIFT_KERB: f64 = 7.0;
pub(crate) const LIFT_DASH: f64 = 8.0;
const REACH: f64 = HALF + street::VERGE_W + 2.0; // nothing of a lattice road is farther than this from its centre line
const STEP: f64 = 96.0; // 10 steps per 960-unit segment
const HOUSE_REACH: f64 = 1500.0; // a house is within this of its lot's centre (which chunk it belongs to)

// Which ways a road leaves a node: north, east, south, west.
pub(crate) fn sides(ctx: &Ctx, x: i32, y: i32) -> [bool; 4] {
    // (a road that ends where an organic town begins goes on, as far as the node is concerned, into the cell the lattice dropped)
    let n = ctx.lat.at(x, y - 1) != 0 || ctx.lat.virt_at(x, y, 0);
    let e = ctx.lat.at(x + 1, y) != 0 || ctx.lat.virt_at(x, y, 1);
    let s = ctx.lat.at(x, y + 1) != 0 || ctx.lat.virt_at(x, y, 2);
    let w = ctx.lat.at(x - 1, y) != 0 || ctx.lat.virt_at(x, y, 3);
    [n, e, s, w]
}

// A node of the lattice that is not just the straight middle of a road gets a junction square and its kerbs stop short.
fn open_node(ctx: &Ctx, x: i32, y: i32) -> bool {
    let way = sides(ctx, x, y);
    let n = way[0];
    let e = way[1];
    let s = way[2];
    let w = way[3];
    let deg = (n as i32) + (e as i32) + (s as i32) + (w as i32);
    if deg == 2 && ((n && s) || (e && w)) {
        return false;
    }
    true
}

// One side of the diagonal of a terrain cell: the part of polygon `p` (cell-local u, v) with sign * (u + v - 1) <= 0.
fn clip_diag(p: &[(f64, f64)], sign: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    let n = p.len();
    for k in 0..n {
        let a = p[k];
        let c = p[(k + 1) % n];
        let da = sign * (a.0 + a.1 - 1.0);
        let dc = sign * (c.0 + c.1 - 1.0);
        if da <= 0.0 {
            out.push(a);
        }
        if (da < 0.0 && dc > 0.0) || (da > 0.0 && dc < 0.0) {
            let t = da / (da - dc);
            out.push((a.0 + (c.0 - a.0) * t, a.1 + (c.1 - a.1) * t));
        }
    }
    out
}

// A patch of road surface in the frame of a road: origin (ax, ay), direction (dx, dy), t along it, o across (to the left). Roads run
// along the axes, so the patch is a rectangle; the part of it inside the chunk is cut along the edges and diagonals of the terrain
// mesh and every piece laid exactly `lift` above the mesh. So the road can neither dip under the ground nor float off it.
pub(crate) fn road_quad(b: &mut Batch, hn: &[f32; 121], lifts: &mut Vec<u8>, ox: f64, oy: f64, ax: f64, ay: f64, dx: f64, dy: f64, t0: f64, t1: f64, o0: f64, o1: f64, lift: f64, col: Color) {
    let nx = -dy;
    let ny = dx;
    let xa = ax + dx * t0 + nx * o0 - ox;
    let ya = ay + dy * t0 + ny * o0 - oy;
    let xb = ax + dx * t1 + nx * o1 - ox;
    let yb = ay + dy * t1 + ny * o1 - oy;
    let x0 = xa.min(xb).max(0.0);
    let x1 = xa.max(xb).min(1000.0);
    let y0 = ya.min(yb).max(0.0);
    let y1 = ya.max(yb).min(1000.0);
    if x1 - x0 < 0.01 || y1 - y0 < 0.01 {
        return;
    }
    // remember the lift of the asphalt and kerbs for whoever stands here (lane markings are too thin to matter)
    if lift < LIFT_DASH && lifts.len() == LIFT_N * LIFT_N {
        let cell = 1000.0 / (LIFT_N as f64);
        let cx0 = ((x0 / cell).floor() as i32).max(0);
        let cx1 = ((x1 / cell).ceil() as i32).min(LIFT_N as i32);
        let cy0 = ((y0 / cell).floor() as i32).max(0);
        let cy1 = ((y1 / cell).ceil() as i32).min(LIFT_N as i32);
        for yy in cy0..cy1 {
            for xx in cx0..cx1 {
                let i = (yy as usize) * LIFT_N + (xx as usize);
                if (lifts[i] as f64) < lift {
                    lifts[i] = lift as u8;
                }
            }
        }
    }
    let i0 = ((x0 / 100.0).floor() as i32).max(0).min(9);
    let i1 = (((x1 / 100.0).ceil() as i32) - 1).max(0).min(9);
    let j0 = ((y0 / 100.0).floor() as i32).max(0).min(9);
    let j1 = (((y1 / 100.0).ceil() as i32) - 1).max(0).min(9);
    for j in j0..j1 + 1 {
        for i in i0..i1 + 1 {
            let cx = (i as f64) * 100.0;
            let cy = (j as f64) * 100.0;
            let u0 = (x0.max(cx) - cx) / 100.0;
            let u1 = (x1.min(cx + 100.0) - cx) / 100.0;
            let v0 = (y0.max(cy) - cy) / 100.0;
            let v1 = (y1.min(cy + 100.0) - cy) / 100.0;
            if u1 - u0 < 1e-4 || v1 - v0 < 1e-4 {
                continue;
            }
            let k = (j as usize) * 11 + (i as usize);
            let h00 = hn[k] as f64;
            let h10 = hn[k + 1] as f64;
            let h01 = hn[k + 11] as f64;
            let h11 = hn[k + 12] as f64;
            let rect = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)];
            // a cell that is flat (most of a town is) needs no cut along its diagonal
            let flat = (h00 + h11 - h10 - h01).abs() < 0.05;
            for side in 0..2 {
                if flat && side == 1 {
                    break;
                }
                let poly = if flat { rect.to_vec() } else { clip_diag(&rect, if side == 0 { 1.0 } else { -1.0 }) };
                if poly.len() < 3 {
                    continue;
                }
                let mut pts: Vec<Vec3> = Vec::new();
                for q in 0..poly.len() {
                    let (u, v) = poly[q];
                    let h = if side == 0 { h00 + u * (h10 - h00) + v * (h01 - h00) } else { h11 + (1.0 - u) * (h01 - h11) + (1.0 - v) * (h10 - h11) };
                    pts.push(pt(cx + u * 100.0, h + lift, cy + v * 100.0));
                }
                let below = pts[0] + Vec3::new(0.0, -2.0, 0.0);
                for q in 1..pts.len() - 1 {
                    // skip slivers left by a corner that sits on the diagonal
                    if (pts[q] - pts[0]).cross(pts[q + 1] - pts[0]).length() < 1e-7 {
                        continue;
                    }
                    tri_pts(b, pts[0], pts[q], pts[q + 1], below, col);
                }
            }
        }
    }
}

pub fn add_roads(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], lifts: &mut Vec<u8>, cx: i32, cy: i32, detail: bool) {
    let x_lo = (cx as f64) * 1000.0;
    let y_lo = (cy as f64) * 1000.0;
    let x_hi = x_lo + 1000.0;
    let y_hi = y_lo + 1000.0;
    let o = OMT as f64;
    for k in 0..ctx.lat.nseg {
        let s = ctx.lat.seg[k];
        let ax = (s[0] as f64) * o;
        let ay = (s[1] as f64) * o;
        let bx = (s[2] as f64) * o;
        let by = (s[3] as f64) * o;
        if ax.max(bx) + REACH < x_lo || ax.min(bx) - REACH >= x_hi || ay.max(by) + REACH < y_lo || ay.min(by) - REACH >= y_hi {
            continue;
        }
        let horizontal = s[1] == s[3];
        let dx = if horizontal { 1.0 } else { 0.0 };
        let dy = if horizontal { 0.0 } else { 1.0 };
        let open_a = open_node(ctx, s[0], s[1]);
        let open_b = open_node(ctx, s[2], s[3]);
        let kt0 = if open_a { HALF } else { 0.0 };
        let kt1 = if open_b { o - HALF } else { o };
        // the richer look (street.rs): what is painted at its two ends, and where the wear of the wheels fades out
        let dir = if horizontal { 1 } else { 2 };
        let none = (false, false);
        let marks_a = if pal.rich { street::arm_marks(ctx, s[0], s[1], dir) } else { none };
        let marks_b = if pal.rich { street::arm_marks(ctx, s[2], s[3], (dir + 2) & 3) } else { none };
        let mut run = street::Run::new(ax, ay, dx, dy, CURB_IN);
        if open_a {
            run.f0 = HALF;
        }
        if open_b {
            run.f1 = o - HALF;
        }
        for st in 0..10 {
            let t0 = (st as f64) * STEP;
            let t1 = t0 + STEP;
            // (the richer look has soft repairs of its own in the shader: these squares of another grey are the plain look's)
            let patch = !pal.rich && hash2(s[0] * 11 + (st as i32), s[1] * 7 + s[3] * 3, 91) > 0.82;
            let asphalt = if patch { pal.asphalt_patch } else { pal.asphalt };
            // the asphalt stops at a junction square, like the kerbs: two road surfaces in the same plane would flicker
            let k0 = t0.max(kt0);
            let k1 = t1.min(kt1);
            if k1 > k0 {
                let at = street::start(b);
                b.mat = if pal.rich { MAT_STREET } else { MAT_ASPHALT };
                road_quad(b, hn, lifts, x_lo, y_lo, ax, ay, dx, dy, k0, k1, -CURB_IN, CURB_IN, LIFT_ASPHALT, asphalt);
                if pal.rich {
                    street::data_road(b, at, x_lo, y_lo, &run, &Vec::new());
                }
                if detail {
                    let at = street::start(b);
                    b.mat = if pal.rich { MAT_KERB } else { MAT_CONCRETE };
                    road_quad(b, hn, lifts, x_lo, y_lo, ax, ay, dx, dy, k0, k1, CURB_IN, HALF, LIFT_KERB, pal.kerb);
                    road_quad(b, hn, lifts, x_lo, y_lo, ax, ay, dx, dy, k0, k1, -HALF, -CURB_IN, LIFT_KERB, pal.kerb);
                    if pal.rich {
                        street::data_kerb(b, at, x_lo, y_lo, &run, street::KERB_BAND);
                        street::lattice_edges(b, pal, hn, x_lo, y_lo, ax, ay, dx, dy, k0, k1);
                    }
                }
            }
            if detail && st % 2 == 0 && t0 >= kt0 && t1 <= kt1 {
                let d0 = (t0 + 16.0).max(street::mark_reach(marks_a));
                let d1 = (t1 - 16.0).min(o - street::mark_reach(marks_b));
                if d1 - d0 >= 20.0 {
                    let at = street::start(b);
                    b.mat = MAT_PAINT;
                    road_quad(b, hn, lifts, x_lo, y_lo, ax, ay, dx, dy, d0, d1, -5.0, 5.0, LIFT_DASH, pal.dash);
                    if pal.rich {
                        street::keep(b, at);
                    }
                }
            }
        }
        if detail && pal.rich {
            street::draw_marks(b, pal, hn, lifts, x_lo, y_lo, ax, ay, dx, dy, marks_a);
            street::draw_marks(b, pal, hn, lifts, x_lo, y_lo, bx, by, -dx, -dy, marks_b);
        }
    }
    // junction squares
    for gy in 0..WN {
        for gx in 0..WN {
            if ctx.lat.kind[(gy * WN + gx) as usize] == 0 {
                continue;
            }
            let nx = ctx.lat.x0 + gx;
            let ny = ctx.lat.y0 + gy;
            let px = (nx as f64) * o;
            let py = (ny as f64) * o;
            let reach = if pal.rich { HALF + street::VERGE_W } else { HALF };
            if px + reach < x_lo || px - reach >= x_hi || py + reach < y_lo || py - reach >= y_hi {
                continue;
            }
            if open_node(ctx, nx, ny) {
                let at = street::start(b);
                b.mat = if pal.rich { MAT_STREET } else { MAT_ASPHALT };
                road_quad(b, hn, lifts, x_lo, y_lo, px, py, 1.0, 0.0, -HALF, HALF, -HALF, HALF, LIFT_ASPHALT, pal.asphalt);
                if pal.rich {
                    street::data_flat(b, at);
                    if detail {
                        street::junction_kerbs(b, pal, hn, x_lo, y_lo, px, py, sides(ctx, nx, ny));
                    }
                }
            }
        }
    }
}
// A house on a lot: everything the mesh and the obstacle (collision) are made from, so that they cannot disagree. In the lot's frame:
// origin (lcx, lcy), front direction (fx, fy), width w across it and depth d, its front wall front_b from the origin, centred `shift`
// sideways. `base` is the floor height of the pad it stands on.
#[derive(Clone, Copy)]
pub struct HouseSpec {
    pub civic: u8,
    pub lcx: f64,
    pub lcy: f64,
    pub fx: f64,
    pub fy: f64,
    pub w: f64,
    pub d: f64,
    pub front_b: f64,
    pub shift: f64,
    pub storeys: i32,
    pub wi: usize,
    pub ri: usize,
    pub pitched: bool,
    pub ridge_lat: bool,
    pub base: f64,
    pub door_side: i8, // the side an edit file set the door on (+1 or -1 along `a`), 0: the lot's own draw
}

impl HouseSpec {
    // Where the front door is, across the front, in the richer look and in a house one can walk into. The planner puts it a quarter of the
    // width from one end of a small house and a twelfth beside the middle of a wide one; which side is the lot's own draw, and the plan is
    // mirrored to it (housewalk::make_plan). So the closed house, its path and its gate know the door without a plan.
    pub fn door(&self) -> f64 {
        if !worldgen::civic::planned(self.civic) {
            if self.civic == sites::SHED {
                return sites::SHED_MID;
            }
            return self.shift;
        }
        let part = if crate::housewalk::modules_for(self) == 2 { 0.25 } else { 1.0 / 12.0 };
        let side = if self.door_side != 0 {
            self.door_side as f64
        } else if hash2(self.lcx.floor() as i32, self.lcy.floor() as i32, 347) < 0.5 {
            -1.0
        } else {
            1.0
        };
        self.shift + side * part * self.w
    }

    // The height of storey k's foot: the base for the first, and its floor is GROUND_UP above.
    pub fn level(&self, k: i32) -> f64 {
        self.base + (k as f64) * sites::storey(self.civic)
    }

    // The top of the walls.
    pub fn top(&self) -> f64 {
        self.base + sites::height(self)
    }

    // The storey that height z is in, by the feet of the storeys, from 0.
    pub fn storey_at(&self, z: f64) -> usize {
        ((z - self.base) / sites::storey(self.civic)).floor().max(0.0) as usize
    }

    // How high its doorway is: a house of one storey has its ceiling in the way (housewalk.rs, add_cuts).
    pub fn door_h(&self) -> f64 {
        if self.storeys > 1 { DOOR_H } else { DOOR_H.min(sites::height(self) - GROUND_UP - 4.0) }
    }
}

// How a closed house shows its front door.
#[derive(Clone, Copy)]
struct Front {
    working: bool, // doors work (doors.rs): it is as wide, and hangs as, the one the open house will have there
    open: bool,    // it was left open, or is broken down: one looks into a dim hall
}

// The dim hall behind an open front door, from afar.
fn hall(b: &mut Batch, pal: &Pal, s: &HouseSpec) -> Color {
    b.mat = MAT_PLASTER | MAT_INDOOR | if nightlights::at_home(s, 0, s.door(), s.front_b) { MAT_LIT } else { 0 };
    pal.hex(0x6e5a48)
}

// The house of grid lot k of the context (the draws of the lot's generator, in order).
fn grid_spec(ctx: &Ctx, k: usize) -> HouseSpec {
    grid_spec_of(&ctx.seed, &ctx.lots[k], ctx.lot_h[k])
}

// The house of a grid lot standing on a pad of height `base` (what the distant houses use, with the height of the far map).
pub fn grid_spec_of(seed: &Seed, lot: &Lot, base: f64) -> HouseSpec {
    let (mut r, w, d) = worldgen::civic::footprint(seed, lot.x, lot.y);
    let front_b = 690.0 - SETBACK - r.next() * 40.0;
    let shift = (r.next() - 0.5) * 80.0;
    let mut storeys = 1 + (r.next() * (if lot.town { 3.0 } else { 2.0 })) as i32;
    if storeys > 3 {
        storeys = 3;
    }
    let mut wi = (r.next() * 4.0) as usize;
    if wi > 3 {
        wi = 3;
    }
    let mut ri = (r.next() * 4.0) as usize;
    if ri > 3 {
        ri = 3;
    }
    let pitched = r.next() < 0.7;
    let ridge_lat = r.next() < 0.7;
    let fx = dir_x(lot.front) as f64;
    let fy = dir_y(lot.front) as f64;
    crate::civic::spec(HouseSpec { civic: if seed.civic { lot.civic } else { 0 }, lcx: (lot.x * OMT) as f64, lcy: (lot.y * OMT) as f64, fx: fx, fy: fy, w: w, d: d, front_b: front_b, shift: shift, storeys: storeys, wi: wi, ri: ri, pitched: pitched, ridge_lat: ridge_lat, base: base, door_side: 0 })
}

// The house of organic lot k of the context: it faces its street, at the angle of the street there.
fn organic_spec(ctx: &Ctx, k: usize) -> HouseSpec {
    organic_spec_of(&ctx.seed, &ctx.olots[k])
}

// The house of an organic lot of a town's plan.
pub fn organic_spec_of(seed: &Seed, lot: &OLot) -> HouseSpec {
    let mut key = seed.key();
    key.word("obld");
    key.int(lot.tx as i64);
    key.int(lot.ty as i64);
    key.int(lot.idx as i64);
    let mut r = MixRng::from_key(&key);
    let mut storeys = 1 + (r.next() * 3.0) as i32;
    if storeys > 3 {
        storeys = 3;
    }
    let mut wi = (r.next() * 4.0) as usize;
    if wi > 3 {
        wi = 3;
    }
    let mut ri = (r.next() * 4.0) as usize;
    if ri > 3 {
        ri = 3;
    }
    let pitched = r.next() < 0.7;
    let ridge_lat = r.next() < 0.7;
    let mut pitched = pitched;
    if lot.tx == worldgen::isleroads::FARM {
        // a house on its own in the country
        storeys = 1 + storeys / 3;
        pitched = true;
    }
    if lot.civic == 0 && worldgen::roads::in_centre(seed, lot.tx, lot.ty, lot.px, lot.py) {
        // between the blocks of a large town's centre: a town house, tall, with a flat roof, and never of wood
        storeys = 3;
        pitched = false;
        while (wi * 5 + ri * 3 + 3) % 7 < 3 {
            ri = (ri + 1) % 4; // (see wall_material)
        }
    }
    crate::civic::spec(HouseSpec { civic: if seed.civic { lot.civic } else { 0 }, lcx: lot.x, lcy: lot.y, fx: lot.fx, fy: lot.fy, w: lot.w, d: lot.d, front_b: lot.front_b, shift: lot.shift, storeys: storeys, wi: wi, ri: ri, pitched: pitched, ridge_lat: ridge_lat, base: lot.alt, door_side: 0 })
}

// The house a line of an edit file places, on the level `base` (terrain.rs: its pad). Its middle is the line's place, which names it
// as a lot's origin names a lot's; nothing is drawn by a hash.
pub fn placed_spec(p: &edits::Place, base: f64) -> HouseSpec {
    let (w, d) = p.dimensions();
    HouseSpec { civic: 0, lcx: p.x, lcy: p.y, fx: p.fx, fy: p.fy, w: w, d: d, front_b: d * 0.5, shift: 0.0, storeys: p.storeys as i32, wi: p.walls as usize, ri: p.roof as usize, pitched: p.shape != edits::SHAPE_FLAT, ridge_lat: p.shape != edits::SHAPE_FRONT, base: base, door_side: p.door }
}

// The four corners of the house (back-left, back-right, front-right, front-left) in game coordinates, as (x, y).
fn house_corners(s: &HouseSpec, cxs: &mut [f64; 4], cys: &mut [f64; 4]) {
    let lx = -s.fy;
    let ly = s.fx;
    let a0 = -s.w * 0.5 + s.shift;
    let a1 = s.w * 0.5 + s.shift;
    let b0 = s.front_b - s.d;
    let b1 = s.front_b;
    let ab = [[a0, b0], [a1, b0], [a1, b1], [a0, b1]];
    for i in 0..4 {
        cxs[i] = s.lcx + lx * ab[i][0] + s.fx * ab[i][1];
        cys[i] = s.lcy + ly * ab[i][0] + s.fy * ab[i][1];
    }
}

// The height of the roof ridge above the top of the walls (a pitched roof rises to a ridge; a flat one is a slab 6 units up).
fn roof_rise(s: &HouseSpec) -> f64 {
    if crate::lodge::is(s.civic) {
        return crate::lodge::rise(s);
    }
    if let Some(rise) = crate::wharf::rise(s) {
        return rise;
    }
    (if s.ridge_lat { s.d } else { s.w }) * 0.32
}

// The rise of the roof as the distant stand-in draws it: the ridge's height for a pitched roof, 6 units for a flat one.
pub fn far_rise(s: &HouseSpec) -> f64 {
    if s.pitched {
        roof_rise(s)
    } else {
        6.0
    }
}

// The middle of the house's footprint in game coordinates (as the obstacle has it).
pub fn house_centre(s: &HouseSpec) -> (f64, f64) {
    let lx = -s.fy;
    let ly = s.fx;
    let bm = s.front_b - s.d * 0.5;
    (s.lcx + lx * s.shift + s.fx * bm, s.lcy + ly * s.shift + s.fy * bm)
}

// Is a house of the seed's taken away by an edit file (edits.rs)? By its footprint's middle. The buildings of the outposts are parts
// of a larger thing and stay.
pub fn house_gone(edits: &Edits, s: &HouseSpec) -> bool {
    // No house, room plan or distant roof on a public square or a playground.
    if worldgen::civic::park(s.civic) {
        return true;
    }
    if edits.removals.len() == 0 || worldgen::civic::fixed(s.civic) {
        return false;
    }
    let (x, y) = house_centre(s);
    edits.gone(edits::HOUSE, x, y)
}

// The collision volume of a house: the footprint rectangle, from the floor to the walls' top, with the roof's profile above.
pub fn house_obstacle(s: &HouseSpec) -> Obstacle {
    let lx = -s.fy;
    let ly = s.fx;
    let am = s.shift;
    let bm = (s.front_b - s.d + s.front_b) * 0.5;
    let top = s.top();
    let mut o = Obstacle::new(KIND_BOX);
    o.x = s.lcx + lx * am + s.fx * bm;
    o.y = s.lcy + ly * am + s.fy * bm;
    o.ux = lx;
    o.uy = ly;
    o.hu = s.w * 0.5;
    o.hv = s.d * 0.5;
    o.z0 = s.base - 10.0;
    o.top = top;
    o.house = true;
    o.civic = s.civic;
    o.lot_x = s.lcx;
    o.lot_y = s.lcy;
    o.door_side = s.door_side;
    if s.pitched {
        o.rise = roof_rise(s);
        o.ridge = if s.ridge_lat { RIDGE_U } else { RIDGE_V }; // lateral ridge: along the lot's lateral axis (u)
    } else {
        o.rise = 6.0;
        o.ridge = RIDGE_NONE;
    }
    o
}

// What the walls of a house are made of, from its own look numbers (a brick house has the warm wall colours' tint in the pattern).
pub fn wall_material(s: &HouseSpec) -> u8 {
    if crate::wharf::is(s.civic) {
        return crate::wharf::wall_material(s);
    }
    if s.civic != 0 {
        return if s.civic == worldgen::civic::POWER { MAT_BRICK } else if s.civic == worldgen::outposts::WATCH || s.civic == worldgen::civic::BARN || crate::lodge::is(s.civic) { MAT_SIDING } else { MAT_PLASTER };
    }
    let k = (s.wi * 5 + s.ri * 3 + (s.storeys as usize)) % 7;
    if k < 3 {
        MAT_SIDING
    } else if k < 5 {
        MAT_BRICK
    } else {
        MAT_PLASTER
    }
}

// A box in a house's own frame: `a` across the front, `f` forward, both game units from the lot's origin, `h` up.
pub(crate) struct Frame {
    pub x: f64,
    pub y: f64,
    pub fx: f64,
    pub fy: f64,
}

impl Frame {
    pub fn at(&self, a: f64, f: f64, h: f64) -> Vec3 {
        pt(self.x - self.fy * a + self.fx * f, h, self.y + self.fx * a + self.fy * f)
    }

    pub fn cuboid(&self, b: &mut Batch, a0: f64, a1: f64, f0: f64, f1: f64, h0: f64, h1: f64, col: Color) {
        let inside = self.at((a0 + a1) * 0.5, (f0 + f1) * 0.5, (h0 + h1) * 0.5);
        let p = [self.at(a0, f0, h0), self.at(a1, f0, h0), self.at(a1, f1, h0), self.at(a0, f1, h0), self.at(a0, f0, h1), self.at(a1, f0, h1), self.at(a1, f1, h1), self.at(a0, f1, h1)];
        quad_pts(b, p[4], p[5], p[6], p[7], inside, col);
        quad_pts(b, p[0], p[1], p[2], p[3], inside, col);
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad_pts(b, p[i], p[j], p[j + 4], p[i + 4], inside, col);
        }
    }
}

// A window on one wall: `side` 0 front, 1 back, 2 and 3 the ends; `u` its middle along the wall, from `h0` up, half width `hw`, height
// `hh`. The open house's (interior.rs), flat on the wall: its frame, in front of it what one sees through it, and a tin sill. Not `near` (a far
// chunk, where the bars are thinner than a pixel): the frame and one pane.
pub(crate) fn rich_window(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, side: usize, u: f64, h0: f64, hw: f64, hh: f64, near: bool) {
    let wood = roompaint::woodwork(pal, s);
    // somebody at home behind this pane? (it means nothing by day)
    let (wa, wf) = if side == 0 {
        (u, s.front_b)
    } else if side == 1 {
        (u, s.front_b - s.d)
    } else if side == 2 {
        (s.shift + s.w * 0.5, u)
    } else {
        (s.shift - s.w * 0.5, u)
    };
    let storey = s.storey_at(h0);
    let home = nightlights::at_home(s, storey, wa, wf);
    // from the wall's own frame (along, outwards) to the house's
    let place = |b: &mut Batch, u0: f64, u1: f64, o0: f64, o1: f64, y0: f64, y1: f64, col: Color| {
        if side == 0 {
            fr.cuboid(b, u0, u1, s.front_b + o0, s.front_b + o1, y0, y1, col);
        } else if side == 1 {
            fr.cuboid(b, u0, u1, s.front_b - s.d - o1, s.front_b - s.d - o0, y0, y1, col);
        } else if side == 2 {
            fr.cuboid(b, s.shift + s.w * 0.5 + o0, s.shift + s.w * 0.5 + o1, u0, u1, y0, y1, col);
        } else {
            fr.cuboid(b, s.shift - s.w * 0.5 - o1, s.shift - s.w * 0.5 - o0, u0, u1, y0, y1, col);
        }
    };
    let flat = |b: &mut Batch, u0: f64, u1: f64, y0: f64, y1: f64, o: f64, col: Color| {
        let p = |a: f64, y: f64| {
            if side == 0 {
                fr.at(a, s.front_b + o, y)
            } else if side == 1 {
                fr.at(a, s.front_b - s.d - o, y)
            } else if side == 2 {
                fr.at(s.shift + s.w * 0.5 + o, a, y)
            } else {
                fr.at(s.shift - s.w * 0.5 - o, a, y)
            }
        };
        quad_pts(b, p(u0, y0), p(u1, y0), p(u1, y1), p(u0, y1), fr.at(s.shift, s.front_b - s.d * 0.5, y0), col);
    };
    // through most of them one sees the dark of the room: few have their glass
    let pane = |b: &mut Batch, n: i32, u0: f64, u1: f64, y0: f64, y1: f64| {
        if home || roompaint::chance(s, storey as usize, u + 5.0 * h0 + 97.0 * (side as f64), 7443 + n) < 0.22 {
            b.mat = if home { MAT_GLASS | MAT_LIT } else { MAT_GLASS };
            flat(b, u0, u1, y0, y1, 2.6, pal.glass);
        } else {
            b.mat = MAT_PLAIN;
            flat(b, u0, u1, y0, y1, 2.6, pal.hex(0x2a2a28));
        }
    };
    b.mat = MAT_PLAIN;
    flat(b, u - hw, u + hw, h0, h0 + hh, 1.0, wood);
    walls::lintel(b, fr, pal, s, side, [u - hw, u + hw], h0 + hh, near);
    b.mat = MAT_PLAIN;
    let w = 2.6;
    if !near {
        pane(b, 0, u - hw + w, u + hw - w, h0 + w, h0 + hh - w);
        return;
    }
    let panes = ((hw * 2.0 / 42.0 + 0.5) as i32).max(2);
    let rail = h0 + hh * 0.70;
    let v = if side == 0 { s.front_b } else if side == 1 { s.front_b - s.d } else if side == 2 { s.shift + s.w * 0.5 } else { s.shift - s.w * 0.5 };
    let split = interior::lights(s, storey as usize, u, v);
    for p in 0..panes {
        let u0 = u - hw + 2.0 * hw * (p as f64) / (panes as f64) + if p == 0 { w } else { 1.6 };
        let u1 = u - hw + 2.0 * hw * ((p + 1) as f64) / (panes as f64) - if p + 1 == panes { w } else { 1.6 };
        if split || p == 0 {
            pane(b, 2 * p, u0, u1, h0 + w, rail);
            pane(b, 2 * p + 1, u0, u1, rail + 2.0, h0 + hh - w);
        } else {
            pane(b, 2 * p, u0, u1, h0 + w, h0 + hh - w);
        }
    }
    b.mat = MAT_PLAIN;
    place(b, u - hw - 2.5, u + hw + 2.5, -1.0, 3.5, h0 - 1.4, h0 + 0.4, roompaint::tin(pal));
}

// The roof, the chimney and the corner boards of a house in the richer look: a roof with thickness that overhangs the walls. The walls,
// their height and the ridge are the plain house's, so the collision and the distant stand-ins still fit.
fn rich_roof(b: &mut Batch, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, wall_mat: u8) {
    roof_on(b, &Frame { x: s.lcx - ox, y: s.lcy - oy, fx: s.fx, fy: s.fy }, pal, s, wall_mat);
}

pub(crate) const ROOF_THICK: f64 = 7.0; // a pitched one's tiles, over the shape that is met

// Where the chimney stands, in the house's frame: near one end of the ridge, a little down the slope. None: the house has none.
pub(crate) fn chimney(s: &HouseSpec) -> Option<(f64, f64)> {
    if !s.pitched || (s.wi + s.storeys as usize) % 3 == 0 || crate::barn::is(s.civic) || crate::lodge::is(s.civic) || crate::wharf::is(s.civic) {
        return None;
    }
    let span = if s.ridge_lat { s.d * 0.5 } else { s.w * 0.5 };
    let len = (if s.ridge_lat { s.w * 0.5 } else { s.d * 0.5 }) + 18.0;
    let am = s.shift;
    let fm = (s.front_b - s.d + s.front_b) * 0.5;
    let cu = (len - 18.0) * 0.55 * (if s.ri % 2 == 0 { 1.0 } else { -1.0 });
    let cv = span * 0.22;
    Some(if s.ridge_lat { (am + cu, fm + cv) } else { (am + cv, fm + cu) })
}

// The same, in a frame the caller has.
pub(crate) fn roof_on(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, wall_mat: u8) {
    let wall = crate::civic::wall_colour(pal, s);
    let roof = pal.roofs[s.ri];
    let old = pal.rich && (crate::barn::is(s.civic) || crate::lodge::is(s.civic) || crate::portside::is(s.civic));
    let trim = if old { crate::oldtrade::eaves(pal) } else { roompaint::woodwork(pal, s) };
    let roof_mat = if (s.ri + s.wi) % 3 == 0 { MAT_TILE } else { MAT_SHINGLE };
    let a0 = s.shift - s.w * 0.5;
    let a1 = s.shift + s.w * 0.5;
    let f0 = s.front_b - s.d;
    let f1 = s.front_b;
    let am = s.shift;
    let fm = (f0 + f1) * 0.5;
    let top = s.top();
    if s.pitched {
        let rh = roof_rise(s);
        let thick = ROOF_THICK;
        // half the span the roof slopes over, and half the length of the ridge
        let span = if s.ridge_lat { s.d * 0.5 } else { s.w * 0.5 };
        let len = (if s.ridge_lat { s.w * 0.5 } else { s.d * 0.5 }) + 18.0;
        let slope = rh / span;
        let over = (12.0 / slope).min(26.0).max(8.0); // eaves past the walls, less on a steep roof so that they stay above the windows
        let at = |v: f64, u: f64, h: f64| if s.ridge_lat { fr.at(am + u, fm + v, h) } else { fr.at(am + v, fm + u, h) };
        // gables: the wall up to the ridge
        b.mat = wall_mat;
        let was = b.grain;
        b.grain = weathered(pal, s, top + rh);
        let inner = at(0.0, 0.0, top);
        for e in 0..2 {
            let u = if e == 0 { len - 18.0 } else { 18.0 - len };
            tri_pts(b, at(-span, u, top), at(span, u, top), at(0.0, u, top + rh), inner, wall);
        }
        b.grain = was;
        let low = top - slope * over;
        for k in 0..2 {
            let sg = if k == 0 { 1.0 } else { -1.0 };
            let v = sg * (span + over);
            let mid = at(sg * span * 0.5, 0.0, top + rh * 0.5 + thick * 0.5 - 2.0);
            b.mat = roof_mat;
            quad_pts(b, at(0.0, -len, top + rh + thick), at(0.0, len, top + rh + thick), at(v, len, low + thick), at(v, -len, low + thick), mid, roof);
            b.mat = MAT_WOOD;
            quad_pts(b, at(0.0, -len, top + rh), at(0.0, len, top + rh), at(v, len, low), at(v, -len, low), at(sg * span * 0.5, 0.0, top + rh + 20.0), trim);
            b.mat = MAT_PLAIN;
            quad_pts(b, at(v, -len, low - 3.0), at(v, len, low - 3.0), at(v, len, low + thick), at(v, -len, low + thick), mid, trim);
            for e in 0..2 {
                let u = if e == 0 { len } else { -len };
                quad_pts(b, at(0.0, u, top + rh - 4.0), at(v, u, low - 4.0), at(v, u, low + thick), at(0.0, u, top + rh + thick), mid, trim);
            }
        }
        if pal.rich && s.civic == 0 {
            // tin gutters under the eaves, and pipes down two corners
            let tin = roompaint::tin(pal);
            b.mat = MAT_PLAIN;
            for k in 0..2 {
                let sg = if k == 0 { 1.0 } else { -1.0 };
                let v = sg * (span + over + 1.2);
                let q = |v: f64, u: f64, h: f64| at(v, u * (len - 1.0), h);
                let (near, far, high, deep) = (v, v + sg * 5.0, low + 2.0, low - 2.6);
                let mid = at(v + sg * 2.5, 0.0, low);
                quad_pts(b, q(far, -1.0, high), q(far, 1.0, high), q(far, 1.0, deep), q(far, -1.0, deep), mid, tin);
                quad_pts(b, q(near, -1.0, deep), q(near, 1.0, deep), q(far, 1.0, deep), q(far, -1.0, deep), mid, tin);
                quad_pts(b, q(near, -1.0, high - 0.4), q(near, 1.0, high - 0.4), q(far, 1.0, high - 0.4), q(far, -1.0, high - 0.4), mid, pal.hex(0x3a3a37));
                // (the pipe stands a hand off the wall, clear of the corner board)
                let u = sg * (len - 18.0 - 9.0);
                let corner = |dv: f64, du: f64, h: f64| at(sg * (span + 2.0 + dv), u + du, h);
                let foot = s.base + 10.0;
                for n in 0..3 {
                    let (p0, p1) = if n == 0 { ((0.0, -1.7), (3.4, -1.7)) } else if n == 1 { ((3.4, -1.7), (3.4, 1.7)) } else { ((3.4, 1.7), (0.0, 1.7)) };
                    quad_pts(b, corner(p0.0, p0.1, foot), corner(p1.0, p1.1, foot), corner(p1.0, p1.1, top - 9.0), corner(p0.0, p0.1, top - 9.0), corner(1.7, 0.0, top), tin);
                    // the bend out to the gutter
                    let out = over - 2.0;
                    quad_pts(b, corner(p0.0, p0.1, top - 9.0), corner(p1.0, p1.1, top - 9.0), corner(p1.0 + out, p1.1, low - 1.0), corner(p0.0 + out, p0.1, low - 1.0), corner(1.7 + out * 0.5, 0.0, (top - 10.0 + low) * 0.5), tin);
                }
            }
            aerial(b, fr, pal, s, top + rh, if s.ridge_lat { (am - (len - 18.0) * 0.4, fm) } else { (am, fm - (len - 18.0) * 0.4) });
        }
        if let Some((ca, cf)) = chimney(s) {
            b.mat = MAT_BRICK;
            let was = b.grain;
            b.grain = if pal.rich { roompaint::foot_byte(top - 180.0) } else { GRAIN_NONE };
            fr.cuboid(b, ca - 17.0, ca + 17.0, cf - 17.0, cf + 17.0, top + rh * 0.4, top + rh + 34.0, roompaint::chimney(pal));
            b.grain = was;
            b.mat = MAT_CONCRETE;
            fr.cuboid(b, ca - 21.0, ca + 21.0, cf - 21.0, cf + 21.0, top + rh + 34.0, top + rh + 41.0, pal.kerb);
        }
    } else {
        // a flat roof behind a parapet
        b.mat = MAT_SHINGLE;
        let q = [fr.at(a0, f0, top + 4.0), fr.at(a1, f0, top + 4.0), fr.at(a1, f1, top + 4.0), fr.at(a0, f1, top + 4.0)];
        quad_pts(b, q[0], q[1], q[2], q[3], fr.at(am, fm, top - 50.0), roof);
        if s.civic == 0 {
            parapet(b, fr, pal, s, wall_mat, wall);
            return;
        }
        b.mat = MAT_CONCRETE;
        let (o, t, h) = (5.0, 9.0, 20.0);
        fr.cuboid(b, a0 - o, a1 + o, f1 - t, f1 + o, top - 8.0, top + h, trim);
        fr.cuboid(b, a0 - o, a1 + o, f0 - o, f0 + t, top - 8.0, top + h, trim);
        fr.cuboid(b, a0 - o, a0 + t, f0 + t, f1 - t, top - 8.0, top + h, trim);
        fr.cuboid(b, a1 - t, a1 + o, f0 + t, f1 - t, top - 8.0, top + h, trim);
        b.mat = MAT_PLAIN;
        fr.cuboid(b, am - 90.0, am - 40.0, fm - 30.0, fm + 20.0, top + 4.0, top + 34.0, pal.apron); // a ventilator
    }
    // corner boards
    if wall_mat == MAT_SIDING {
        b.mat = MAT_PLAIN;
        let up = if s.pitched { top } else { top - 8.0 }; // (the parapet comes down over the wall, as far out)
        for k in 0..4 {
            let ca = if k & 1 == 0 { a0 } else { a1 };
            let cf = if k & 2 == 0 { f0 } else { f1 };
            fr.cuboid(b, ca - 5.0, ca + 5.0, cf - 5.0, cf + 5.0, s.base + 18.0, up, trim);
        }
    }
}

// A television aerial on some of the roofs, at `at`, its foot at height `z`.
fn aerial(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, z: f64, at: (f64, f64)) {
    if roompaint::chance(s, 0, z - s.base, 7451) > 0.55 {
        return;
    }
    let steel = pal.hex(0x6a6c6b);
    let (a, f) = at;
    b.mat = MAT_PLAIN;
    fr.cuboid(b, a - 0.8, a + 0.8, f - 0.8, f + 0.8, z - 6.0, z + 78.0, steel);
    fr.cuboid(b, a - 0.6, a + 0.6, f - 26.0, f + 22.0, z + 70.0, z + 71.2, steel);
    for n in 0..5 {
        let (v, half) = (f - 24.0 + 11.0 * (n as f64), 15.0 - 1.8 * (n as f64));
        fr.cuboid(b, a - half, a + half, v - 0.5, v + 0.5, z + 71.2, z + 72.2, steel);
    }
}

// The walls of a home with a flat roof go on over it, under a narrow coping of zinc.
fn parapet(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, wall_mat: u8, wall: Color) {
    let (a0, a1, f0, f1) = (s.shift - s.w * 0.5, s.shift + s.w * 0.5, s.front_b - s.d, s.front_b);
    let (am, fm, top) = (s.shift, (f0 + f1) * 0.5, s.top());
    let (o, t, h) = (3.0, 8.0, 17.0); // the coping's edge out of the wall, the wall's thickness, and how high it goes
    let was = b.grain;
    b.mat = wall_mat;
    b.grain = weathered(pal, s, top + h);
    for n in 0..4 {
        // the outer face, seen from outside, and the inner one, from the roof
        for inner in [false, true] {
            let (d, z, way) = if inner { (t, top + 4.0, 20.0) } else { (0.0, top, -20.0) };
            let q = |u: f64, z: f64, back: f64| match n {
                0 => fr.at(am + u * (s.w * 0.5 - d), f1 - d + back, z),
                1 => fr.at(am + u * (s.w * 0.5 - d), f0 + d - back, z),
                2 => fr.at(a1 - d + back, fm + u * (s.d * 0.5 - d), z),
                _ => fr.at(a0 + d - back, fm + u * (s.d * 0.5 - d), z),
            };
            quad_pts(b, q(-1.0, z, 0.0), q(1.0, z, 0.0), q(1.0, top + h, 0.0), q(-1.0, top + h, 0.0), q(0.0, z, way), wall);
        }
    }
    b.grain = was;
    b.mat = MAT_PLAIN;
    let tin = roompaint::tin(pal);
    let (z0, z1, i) = (top + h - 1.0, top + h + 1.5, t + 1.0);
    fr.cuboid(b, a0 - o, a1 + o, f1 - i, f1 + o, z0, z1, tin);
    fr.cuboid(b, a0 - o, a1 + o, f0 - o, f0 + i, z0, z1, tin);
    fr.cuboid(b, a0 - o, a0 + i, f0 + i, f1 - i, z0, z1, tin);
    fr.cuboid(b, a1 - i, a1 + o, f0 + i, f1 - i, z0, z1, tin);
    aerial(b, fr, pal, s, top + 4.0, (am + 30.0, fm - 10.0));
    // the head of the stairwell's shaft, tarred
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, am - 90.0, am - 40.0, fm - 30.0, fm + 20.0, top + 4.0, top + 34.0, pal.plinth);
}

// The byte of an outer wall that has stood in the weather up to height `to` (roompaint.rs); one too high for it says nothing.
pub(crate) fn weathered(pal: &Pal, s: &HouseSpec, to: f64) -> u8 {
    let foot = s.base + 18.0;
    if pal.rich && s.civic != worldgen::civic::FREIGHTER && to - foot < roompaint::OUT_RUN - 8.0 { roompaint::foot_byte(foot) } else { GRAIN_NONE }
}

// Everything of a closed house above its walls and on them, for the richer look: the roof, framed windows on all four sides, and a door
// with a frame, steps and a little roof.
fn rich_house(b: &mut Batch, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, wall_mat: u8, near: bool, front: Front) {
    rich_roof(b, pal, ox, oy, s, wall_mat);
    let fr = Frame { x: s.lcx - ox, y: s.lcy - oy, fx: s.fx, fy: s.fy };
    walls::courses(b, &fr, pal, s);
    let roof = pal.roofs[s.ri];
    let trim = roompaint::woodwork(pal, s);
    let roof_mat = if (s.ri + s.wi) % 3 == 0 { MAT_TILE } else { MAT_SHINGLE };
    let f0 = s.front_b - s.d;
    let f1 = s.front_b;
    let am = s.shift;
    let dm = s.door();
    let fm = (f0 + f1) * 0.5;
    // the door: a frame, two steps and a small roof over it
    let sill = s.base + 18.0;
    // half the width of the door and of its hole, and the door's height: where doors work, those of the open house (interior.rs)
    let (dw, hw, dh) = if front.working { (FRONT_HALF - 1.0, FRONT_HALF, s.door_h() - 1.0) } else { (17.0, 17.0, 70.0) };
    if front.open {
        let dim = hall(b, pal, s);
        fr.cuboid(b, dm - dw, dm + dw, f1 - 1.0, f1 + 0.5, sill, sill + dh, dim);
    } else {
        b.mat = MAT_WOOD;
        fr.cuboid(b, dm - dw, dm + dw, f1 - 1.0, f1 + 2.5, sill, sill + dh, pal.door);
    }
    b.mat = MAT_PLAIN;
    fr.cuboid(b, dm - dw - 6.0, dm - dw, f1 - 1.0, f1 + 1.5, sill, sill + dh + 6.0, trim);
    fr.cuboid(b, dm + dw, dm + dw + 6.0, f1 - 1.0, f1 + 1.5, sill, sill + dh + 6.0, trim);
    fr.cuboid(b, dm - dw, dm + dw, f1 - 1.0, f1 + 1.5, sill + dh, sill + dh + 6.0, trim);
    if !front.open {
        let knob = if front.working { roompaint::aged(pal, BRASS) } else { pal.sock };
        fr.cuboid(b, dm + dw - 7.0, dm + dw - 4.0, f1 + 2.0, f1 + 5.0, sill + 32.0, sill + 36.0, knob);
    }
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, dm - hw - 17.0, dm + hw + 17.0, f1, f1 + 30.0, s.base - 12.0, sill, pal.kerb);
    fr.cuboid(b, dm - hw - 17.0, dm + hw + 17.0, f1 + 30.0, f1 + 46.0, s.base - 12.0, s.base + 9.0, pal.kerb);
    b.mat = roof_mat;
    fr.cuboid(b, dm - hw - 25.0, dm + hw + 25.0, f1, f1 + 40.0, sill + 82.0, sill + 88.0, roof);
    b.mat = MAT_PLAIN;
    fr.cuboid(b, dm - hw - 23.0, dm - hw - 18.0, f1 + 33.0, f1 + 38.0, s.base - 12.0, sill + 82.0, trim);
    fr.cuboid(b, dm + hw + 18.0, dm + hw + 23.0, f1 + 33.0, f1 + 38.0, s.base - 12.0, sill + 82.0, trim);
    // windows: evenly spaced along each wall, on every storey
    for side in 0..4 {
        let long = side < 2;
        let half = if long { s.w * 0.5 } else { s.d * 0.5 };
        let mid = if long { am } else { fm };
        let n = ((half * 2.0 - 60.0) / 150.0).floor().max(1.0) as i32;
        for st in 0..s.storeys {
            let h0 = s.level(st) + 44.0;
            for k in 0..n {
                let u = mid + ((k as f64) + 0.5 - (n as f64) * 0.5) * (half * 2.0 - 60.0) / (n as f64);
                if side == 0 && st == 0 && (u - dm).abs() < 74.0 {
                    continue; // the door is there
                }
                rich_window(b, &fr, pal, s, side, u, h0, 21.0, 38.0, near);
            }
        }
    }
}

// The foot of a house's walls: below the ground at its lowest corner.
fn wall_foot(ctx: &Ctx, cxs: &[f64; 4], cys: &[f64; 4]) -> f64 {
    let mut floor_y = 1.0e9;
    for i in 0..4 {
        let g = ctx.ground(cxs[i], cys[i]);
        if g < floor_y {
            floor_y = g;
        }
    }
    floor_y - 10.0
}

fn plain_roof(b: &mut Batch, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, cxs: &[f64; 4], cys: &[f64; 4], top: f64, inside: Vec3) {
    let wall = crate::civic::wall_colour(pal, s);
    let roof = pal.roofs[s.ri];
    let rh = roof_rise(s);
    if s.pitched {
        let mut pxs = [Vec3::ZERO; 4];
        let mut mids = [Vec3::ZERO; 4]; // ridge height above the middle of edge i
        for i in 0..4 {
            let j = (i + 1) % 4;
            pxs[i] = pt(cxs[i] - ox, top, cys[i] - oy);
            mids[i] = pt((cxs[i] + cxs[j]) * 0.5 - ox, top + rh, (cys[i] + cys[j]) * 0.5 - oy);
        }
        if s.ridge_lat {
            // ridge from the middle of edge 3 to the middle of edge 1: slopes on edges 0 and 2, gables on 3 and 1
            quad_pts(b, pxs[0], pxs[1], mids[1], mids[3], inside, roof);
            quad_pts(b, pxs[2], pxs[3], mids[3], mids[1], inside, roof);
            tri_pts(b, pxs[3], pxs[0], mids[3], inside, wall);
            tri_pts(b, pxs[1], pxs[2], mids[1], inside, wall);
        } else {
            quad_pts(b, pxs[1], pxs[2], mids[2], mids[0], inside, roof);
            quad_pts(b, pxs[3], pxs[0], mids[0], mids[2], inside, roof);
            tri_pts(b, pxs[0], pxs[1], mids[0], inside, wall);
            tri_pts(b, pxs[2], pxs[3], mids[2], inside, wall);
        }
    } else {
        quad_pts(b, pt(cxs[0] - ox, top + 6.0, cys[0] - oy), pt(cxs[1] - ox, top + 6.0, cys[1] - oy), pt(cxs[2] - ox, top + 6.0, cys[2] - oy), pt(cxs[3] - ox, top + 6.0, cys[3] - oy), inside, roof);
    }
}

// A house with rooms: its walls with their openings and everything inside (interior.rs), under the closed house's roof.
pub(crate) fn add_open_house(b: &mut Batch, ctx: &Ctx, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, slot: &PlanSlot, doors: &Doors) -> HouseWalk {
    let mut cxs = [0.0f64; 4];
    let mut cys = [0.0f64; 4];
    house_corners(s, &mut cxs, &mut cys);
    let floor_y = if s.civic == worldgen::civic::BUNKER { s.base - 10.0 } else { wall_foot(ctx, &cxs, &cys) };
    let top = s.top();
    let mut walk = HouseWalk::new(ctx, s, &slot.plan, floor_y, pal.rich, doors);
    walk.add_pieces(&slot.pieces);
    crate::barn::fit(&mut walk);
    crate::lodge::fit(&mut walk);
    crate::civicrooms::fit(&mut walk);
    crate::wharf::fit(&mut walk);
    crate::ladders::fit(&mut walk, ctx);
    if pal.rich {
        light_doors(&mut walk, &slot.plan);
    }
    let wall_mat = wall_material(s);
    let before = b.colors.len();
    let fr = Frame { x: s.lcx - ox, y: s.lcy - oy, fx: s.fx, fy: s.fy };
    interior::draw(b, pal, &fr, &walk, &slot.plan, wall_mat);
    draw_pieces(b, pal, &walk, &slot.pieces, ox, oy);
    if crate::barn::is(s.civic) {
        crate::barn::inside(b, &fr, pal, &walk, doors.worked);
    }
    if crate::lodge::is(s.civic) {
        crate::lodge::inside(b, &fr, pal, s);
    }
    crate::wharf::inside(b, &fr, pal, s);
    if s.civic == worldgen::civic::BUNKER_SHED && !doors.worked {
        crate::bunker::draw_leaf(b, &fr, pal, s, 1.0, false); // for good
    }
    crate::civicrooms::inside(b, &fr, pal, s);
    if pal.rich {
        nightlights::mark_rooms(b, before, &walk, &slot.plan, ox, oy); // the rooms with somebody at home
    }
    walk.tris = (b.colors.len() - before) as u32;
    if s.civic != 0 {
        let first = b.colors.len();
        crate::civic::exterior(b, &fr, pal, s, true);
        crate::breakwall::cut_out(b, first, &fr, &walk.holes);
        crate::ladders::exterior(b, ctx, &fr, pal, s);
    } else if pal.rich {
        rich_roof(b, pal, ox, oy, s, wall_mat);
        let first = b.colors.len();
        walls::courses(b, &fr, pal, s);
        crate::breakwall::cut_out(b, first, &fr, &walk.holes);
    } else {
        let mid = house_centre(s);
        b.mat = wall_mat;
        plain_roof(b, pal, ox, oy, s, &cxs, &cys, top, pt(mid.0 - ox, (floor_y + top) * 0.5, mid.1 - oy));
    }
    if !walk.roofs.is_empty() {
        // where a tree has come down on it: the whole house is in the batch, its rooms among it
        crate::roofcut::add(b, before, &fr, ctx, pal, s, &walk.roofs, Some(&walk), true);
    }
    crate::soot::add(b, before, &fr, s, doors);
    b.mat = MAT_PLAIN;
    walk
}

// Where a piece of furniture stands in a batch about (ox, oy).
pub(crate) fn place_of(h: &HouseWalk, p: &Piece, ox: f64, oy: f64) -> Place {
    let s = &h.spec;
    let (px, py) = housewalk::to_world(s, h.a0, h.f0);
    Place { x: px - ox, y: py - oy, ux: -s.fy, uy: s.fx, vx: s.fx, vy: s.fy, z: h.floor_z(0), storey: sites::storey(s.civic), used: roomuse::of(s, p) }
}

// The furniture of a house with rooms, as its chunk has it: whoever draws the chunk gives what is near the camera its goods (closeups.rs).
pub fn draw_pieces(b: &mut Batch, pal: &Pal, h: &HouseWalk, pieces: &Vec<Piece>, ox: f64, oy: f64) {
    draw_some(b, pal, h, pieces, ox, oy, false);
}

// The same with everything, for pieces that are in no chunk yet.
pub(crate) fn draw_whole(b: &mut Batch, pal: &Pal, h: &HouseWalk, pieces: &Vec<Piece>, ox: f64, oy: f64) {
    draw_some(b, pal, h, pieces, ox, oy, true);
}

fn draw_some(b: &mut Batch, pal: &Pal, h: &HouseWalk, pieces: &Vec<Piece>, ox: f64, oy: f64, whole: bool) {
    let first = b.mats.len();
    for n in 0..pieces.len() {
        if pieces[n].state != REMOVED {
            let at = place_of(h, &pieces[n], ox, oy);
            let hollow = h.hollow && furniture::opens(pieces[n].kind);
            if !whole {
                furniture::add_body(b, &pieces[n], &at, pal, hollow);
            } else if hollow {
                furniture::add_hollow(b, &pieces[n], &at, pal);
            } else {
                add_piece(b, &pieces[n], &at, pal);
            }
        }
    }
    for n in first..b.mats.len() {
        b.mats[n] |= MAT_INDOOR;
    }
}

// Tells the doors that work which of the rooms beside them are lit.
fn light_doors(h: &mut HouseWalk, plan: &HousePlan) {
    if h.doors.is_empty() {
        return;
    }
    let lit = nightlights::lit_rooms(h, plan);
    for n in 0..h.doors.len() {
        let c = h.cuts[h.doors[n].cut];
        let u = (c.lo + c.hi) * 0.5;
        for k in 0..2 {
            let v = if k == 0 { c.t0 - 10.0 } else { c.t1 + 10.0 };
            let (a, f) = if c.along_i { (u, v) } else { (v, u) };
            // (a trap door counts as over the hut's only storey, and lies in the room there)
            let floor = if c.side == housewalk::HATCH { 0 } else { c.floor };
            h.doors[n].lit[k] = nightlights::lit_at(&lit, h, plan, floor, a, f);
        }
    }
}

// The houses round chunk (cx, cy) with their owner's places: those whose place is in the chunk or within `reach` of it, the lattice's
// lots first, then the organic towns', then those an edit file places. A lattice house's place is its lot's origin, an organic or a
// placed one's the middle of its footprint.
// Those an edit file took (house_gone) are left out: whoever needs the houses that stand there asks here, so that all agree. (What
// grows from the lots whether a house stands or not, gardens and the parked cars' rule, reads the lots; and no bush grows where one
// was taken, since the lot's pad keeps them off.)
pub fn houses(ctx: &Ctx, cx: i32, cy: i32, reach: f64, out: &mut Vec<(HouseSpec, f64, f64)>) {
    let x_lo = (cx as f64) * 1000.0 - reach;
    let y_lo = (cy as f64) * 1000.0 - reach;
    let x_hi = (cx as f64) * 1000.0 + 1000.0 + reach;
    let y_hi = (cy as f64) * 1000.0 + 1000.0 + reach;
    for k in 0..ctx.nlots {
        let lot = ctx.lots[k];
        let lcx = (lot.x * OMT) as f64;
        let lcy = (lot.y * OMT) as f64;
        if lcx >= x_lo && lcx < x_hi && lcy >= y_lo && lcy < y_hi {
            let spec = grid_spec(ctx, k);
            if !house_gone(&ctx.edits, &spec) {
                out.push((spec, lcx, lcy));
            }
        }
    }
    for k in 0..ctx.olots.len() {
        let lot = ctx.olots[k];
        if lot.px >= x_lo && lot.px < x_hi && lot.py >= y_lo && lot.py < y_hi {
            let spec = organic_spec(ctx, k);
            if !house_gone(&ctx.edits, &spec) {
                out.push((spec, lot.px, lot.py));
            }
        }
    }
    // the context's pads are those of its placed houses, in the same order
    let mut n = 0;
    for k in 0..ctx.edits.places.len() {
        let p = ctx.edits.places[k];
        if p.kind != edits::HOUSE {
            continue;
        }
        let base = ctx.hpads[n][6];
        n += 1;
        if p.x >= x_lo && p.x < x_hi && p.y >= y_lo && p.y < y_hi {
            out.push((placed_spec(&p, base), p.x, p.y));
        }
    }
}

// The houses a chunk draws that may be opened, in the order it draws them.
pub fn openable_lots(ctx: &Ctx, cx: i32, cy: i32, out: &mut Vec<HouseSpec>) {
    let mut list = Vec::new();
    houses(ctx, cx, cy, 0.0, &mut list);
    for k in 0..list.len() {
        if housewalk::may_open(&list[k].0) {
            out.push(list[k].0);
            if list[k].0.civic == worldgen::civic::BUNKER_SHED {
                out.push(crate::bunker::below(&list[k].0));
            }
        }
    }
}

pub fn all_planned(lots: &Vec<HouseSpec>, plans: &Vec<PlanSlot>) -> bool {
    for k in 0..lots.len() {
        match housewalk::find_plan(plans, &lots[k]) {
            Some(i) => {
                if !plans[i].ready() {
                    return false;
                }
            }
            None => return false,
        }
    }
    true
}

// How many of a chunk's houses are closed ones that show an open front door.
pub fn count_ajar(lots: &Vec<HouseSpec>, open: &Vec<HouseWalk>, doors: &Doors) -> u32 {
    let mut n = 0;
    for k in 0..lots.len() {
        let s = &lots[k];
        if doors.front_open(s) && !open.iter().any(|h| h.spec.lcx == s.lcx && h.spec.lcy == s.lcy) {
            n += 1;
        }
    }
    n
}

// Closed-house breach silhouette: merges touching/overlapping broken holes per wall face into one jagged dark polygon
// offset slightly proud of the wall face (so it never z-fights with the facade) instead of per-cell black cuboids.
fn draw_jagged_breaches(b: &mut Batch, fr: &Frame, pal: &Pal, spec: &HouseSpec, holes: &[housewalk::Cut]) {
    let dark = pal.hex(0x222120);
    let seed = (spec.lcx.floor() as i32).wrapping_mul(73856093) ^ (spec.lcy.floor() as i32).wrapping_mul(19349663);
    b.mat = MAT_PLAIN;
    for side in 0..4i32 {
        let mut rects: Vec<(f64, f64, f64, f64, f64, bool)> = Vec::new();
        for c in holes.iter() {
            if c.side != side {
                continue;
            }
            let v = if side == 0 || side == 2 { c.t0 } else { c.t1 };
            rects.push((c.lo, c.hi, c.z0, c.z1, v, c.along_i));
        }
        if rects.is_empty() {
            continue;
        }
        // Merge overlapping or touching rectangles on this wall face into clusters
        let mut merged = true;
        while merged {
            merged = false;
            let mut i = 0;
            while i < rects.len() {
                let mut j = i + 1;
                while j < rects.len() {
                    let (a, c) = (rects[i], rects[j]);
                    if a.5 == c.5 && a.0 <= c.1 + 1.0 && c.0 <= a.1 + 1.0 && a.2 <= c.3 + 1.0 && c.2 <= a.3 + 1.0 {
                        rects[i] = (a.0.min(c.0), a.1.max(c.1), a.2.min(c.2), a.3.max(c.3), a.4, a.5);
                        rects.remove(j);
                        merged = true;
                    } else {
                        j += 1;
                    }
                }
                i += 1;
            }
        }
        let out_dir = if side == 0 || side == 2 { -1.0 } else { 1.0 };
        for (ci, &(u0, u1, z0, z1, v, along_i)) in rects.iter().enumerate() {
            let (mu, mz) = ((u0 + u1) * 0.5, (z0 + z1) * 0.5);
            let (hu, hz) = ((u1 - u0) * 0.5, (z1 - z0) * 0.5);
            if hu < 0.5 || hz < 0.5 {
                continue;
            }
            let vf = v + out_dir * 1.2;
            let pt_at = |u: f64, pv: f64, z: f64| if along_i { fr.at(u, pv, z) } else { fr.at(pv, u, z) };
            let center = pt_at(mu, vf, mz);
            let inside = pt_at(mu, v - out_dir * 10.0, mz);
            const N: usize = 12;
            let mut rim = [Vec3::ZERO; N];
            let mut base = [Vec3::ZERO; N];
            for k in 0..N {
                let ang = (k as f64 / N as f64) * 6.283185307179586;
                let (ca, sa) = (fang::math::cos(ang as f32) as f64, fang::math::sin(ang as f32) as f64);
                let norm = ca.abs().max(sa.abs()).max(0.001);
                let h = worldgen::hash::hash2(seed ^ (side * 313 + ci as i32 * 97), k as i32, 913);
                // Keep breach organic: slightly pull vertices inward along the perimeter box
                let shrink = 0.72 + 0.28 * h;
                let u = mu + (ca / norm) * hu * shrink;
                let z = mz + (sa / norm) * hz * shrink;
                rim[k] = pt_at(u, vf, z);
                base[k] = pt_at(u, v + out_dir * 0.2, z);
            }
            for k in 0..N {
                let k2 = (k + 1) % N;
                crate::shapes::tri_pts(b, center, rim[k], rim[k2], inside, dark);
                crate::shapes::quad_pts(b, base[k], base[k2], rim[k2], rim[k], inside, dark);
            }
        }
    }
}

// A house a chunk draws: with rooms when the chunk is built that way (`inner`) and its plan fits it, closed otherwise.
fn draw_house(b: &mut Batch, ctx: &Ctx, pal: &Pal, ox: f64, oy: f64, spec: &HouseSpec, detail: bool, inner: bool, plans: &Vec<PlanSlot>, doors: &Doors, open: &mut Vec<HouseWalk>) {
    let worn;
    let mut pal = pal;
    if spec.civic == worldgen::civic::BUNKER_SHED {
        worn = crate::bunker::weathered(pal, spec);
        pal = &worn;
    }
    if inner && housewalk::may_open(spec) {
        if let Some(i) = housewalk::find_plan(plans, spec) {
            if housewalk::fits(spec, &plans[i].plan) {
                open.push(add_open_house(b, ctx, pal, ox, oy, spec, &plans[i], doors));
                return;
            }
        }
    }
    let front = Front { working: doors.worked, open: doors.worked && doors.front_open(spec) };
    let first = b.colors.len();
    add_house(b, ctx, pal, ox, oy, spec, true, detail, front); // doors and windows at any distance: a far chunk's house would grow them on approach
    // what is broken out of its walls is dark from there
    let fr = Frame { x: spec.lcx - ox, y: spec.lcy - oy, fx: spec.fx, fy: spec.fy };
    let mut outer_holes: Vec<housewalk::Cut> = Vec::new();
    for idx in doors.holes_for(spec.lcx, spec.lcy) {
        let h = &doors.holes[idx.1];
        if h.left <= 0.0 && h.cut.side >= 0 {
            outer_holes.push(h.cut);
        }
    }
    if spec.civic != 0 && !outer_holes.is_empty() {
        crate::breakwall::cut_out(b, first, &fr, &outer_holes);
    }
    if !outer_holes.is_empty() {
        draw_jagged_breaches(b, &fr, pal, spec, &outer_holes);
    }
    if !doors.roofs.is_empty() {
        crate::roofcut::add(b, first, &fr, ctx, pal, spec, &doors.roofs, None, detail);
        b.mat = MAT_PLAIN;
    }
    crate::soot::add(b, first, &fr, spec, doors);
}

// The closed house as edit mode shows it before it stands (pointer.rs). No window of it is lit: which are is drawn by the house's name,
// and the name changes as one aims.
pub fn ghost_house(b: &mut Batch, ctx: &Ctx, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, worked: bool) {
    add_house(b, ctx, pal, ox, oy, s, true, true, Front { working: worked, open: false });
    for i in 0..b.mats.len() {
        b.mats[i] &= !MAT_LIT;
    }
}

// Draws a house. `detail` false: the plain box (one quad a wall, no plinth, door or windows) with its roof.
fn add_house(b: &mut Batch, ctx: &Ctx, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, detail: bool, near: bool, front: Front) {
    let wall = crate::civic::wall_colour(pal, s);
    let fx = s.fx;
    let fy = s.fy;
    let lx = -fy;
    let ly = fx;
    let w = s.w;
    let storeys = s.storeys;
    let base = s.base;
    let a0 = -s.w * 0.5 + s.shift;
    let a1 = s.w * 0.5 + s.shift;
    let b0 = s.front_b - s.d;
    let b1 = s.front_b;
    // corners (back-left, back-right, front-right, front-left) in game coordinates
    let mut cxs = [0.0f64; 4];
    let mut cys = [0.0f64; 4];
    house_corners(s, &mut cxs, &mut cys);
    let lcx = s.lcx;
    let lcy = s.lcy;
    let floor_y = wall_foot(ctx, &cxs, &cys);
    let top = s.top();
    let plinth_top = base + 18.0;
    let mid_x = lcx + lx * (s.shift) + fx * (b0 + b1) * 0.5;
    let mid_y = lcy + ly * (s.shift) + fy * (b0 + b1) * 0.5;
    let inside = pt(mid_x - ox, (floor_y + top) * 0.5, mid_y - oy);
    let wall_mat = wall_material(s);
    // walls
    for i in 0..4 {
        let j = (i + 1) % 4;
        let p0 = pt(cxs[i] - ox, floor_y, cys[i] - oy);
        let p1 = pt(cxs[j] - ox, floor_y, cys[j] - oy);
        if detail {
            let q1 = pt(cxs[j] - ox, plinth_top, cys[j] - oy);
            let q0 = pt(cxs[i] - ox, plinth_top, cys[i] - oy);
            b.mat = MAT_CONCRETE;
            quad_pts(b, p0, p1, q1, q0, inside, pal.plinth);
            b.mat = wall_mat;
            let was = b.grain;
            b.grain = weathered(pal, s, top);
            let t1 = pt(cxs[j] - ox, top, cys[j] - oy);
            let t0 = pt(cxs[i] - ox, top, cys[i] - oy);
            quad_pts(b, q0, q1, t1, t0, inside, wall);
            b.grain = was;
        } else {
            let t1 = pt(cxs[j] - ox, top, cys[j] - oy);
            let t0 = pt(cxs[i] - ox, top, cys[i] - oy);
            quad_pts(b, p0, p1, t1, t0, inside, wall);
        }
    }
    if s.civic != 0 {
        let fr = Frame { x: lcx - ox, y: lcy - oy, fx: fx, fy: fy };
        // (a barn's big door stands open where doors do not work, as the open one's leaves do)
        let ajar = front.open || !front.working && crate::barn::is(s.civic);
        crate::civic::closed(b, &fr, pal, s, near, ajar);
        crate::civic::exterior(b, &fr, pal, s, near);
        if near {
            crate::ladders::exterior(b, ctx, &fr, pal, s);
        }
        b.mat = MAT_PLAIN;
        return;
    }
    if pal.rich && detail {
        rich_house(b, pal, ox, oy, s, wall_mat, near, front);
        b.mat = MAT_PLAIN;
        return;
    }
    plain_roof(b, pal, ox, oy, s, &cxs, &cys, top, inside);
    if !detail {
        return;
    }
    // door and windows on the front wall (a hair in front of it)
    let fb = b1 + 2.0;
    let am = (a0 + a1) * 0.5;
    // where doors work the door is where the open house has it, and as large
    let (dm, door_hw, door_top) = if front.working { (s.door(), FRONT_HALF - 1.0, 17.0 + s.door_h()) } else { (am, 32.0, 78.0) };
    let door_col = if front.open { hall(b, pal, s) } else { pal.door };
    let fgx = lcx + fx * fb;
    let fgy = lcy + fy * fb;
    quad_pts(
        b,
        pt(fgx + lx * (dm - door_hw) - ox, base + 18.0, fgy + ly * (dm - door_hw) - oy),
        pt(fgx + lx * (dm + door_hw) - ox, base + 18.0, fgy + ly * (dm + door_hw) - oy),
        pt(fgx + lx * (dm + door_hw) - ox, base + door_top, fgy + ly * (dm + door_hw) - oy),
        pt(fgx + lx * (dm - door_hw) - ox, base + door_top, fgy + ly * (dm - door_hw) - oy),
        inside,
        door_col,
    );
    b.mat = MAT_PLAIN;
    for st in 0..storeys {
        let wy = s.level(st) + 40.0;
        for side in 0..3 {
            if side == 1 && st == 0 {
                continue;
            }
            let ac = am + (((side as f64) - 1.0) * w * 0.3);
            quad_pts(
                b,
                pt(fgx + lx * (ac - 24.0) - ox, wy, fgy + ly * (ac - 24.0) - oy),
                pt(fgx + lx * (ac + 24.0) - ox, wy, fgy + ly * (ac + 24.0) - oy),
                pt(fgx + lx * (ac + 24.0) - ox, wy + 34.0, fgy + ly * (ac + 24.0) - oy),
                pt(fgx + lx * (ac - 24.0) - ox, wy + 34.0, fgy + ly * (ac - 24.0) - oy),
                inside,
                pal.glass,
            );
        }
    }
}

// The houses of a chunk: the lots whose centre is in it are drawn (and every house within reach of the chunk becomes an obstacle,
// so the collision of a chunk knows the houses that overhang it from the next one).
pub fn add_buildings(b: &mut Batch, ctx: &Ctx, pal: &Pal, obs: &mut Vec<Obstacle>, cx: i32, cy: i32, detail: bool, inner: bool, plans: &Vec<PlanSlot>, doors: &Doors, open: &mut Vec<HouseWalk>, screens: &mut Vec<crate::screens::Screen>) {
    let x_lo = (cx as f64) * 1000.0;
    let y_lo = (cy as f64) * 1000.0;
    let x_hi = x_lo + 1000.0;
    let y_hi = y_lo + 1000.0;
    let mut list = Vec::new();
    houses(ctx, cx, cy, HOUSE_REACH, &mut list);
    for k in 0..list.len() {
        let (spec, px, py) = list[k];
        if px >= x_lo && px < x_hi && py >= y_lo && py < y_hi {
            let first = b.colors.len();
            let own = crate::upkeep::own(pal, spec.lcx, spec.lcy);
            let pal = own.as_ref().unwrap_or(pal);
            draw_house(b, ctx, pal, x_lo, y_lo, &spec, detail, inner, plans, doors, open);
            if spec.civic == worldgen::civic::BUNKER_SHED && open.last().map_or(false, |h| h.well.is_some() && !h.buried) {
                // the bunker under it is there when its way in is, and nothing of it is seen otherwise
                let deep = crate::bunker::below(&spec);
                if let Some(i) = housewalk::find_plan(plans, &deep) {
                    open.push(add_open_house(b, ctx, &crate::bunker::weathered(pal, &deep), x_lo, y_lo, &deep, &plans[i], doors));
                }
            }
            if detail {
                crate::screens::collect(b, first, x_lo, y_lo, Some(&spec), screens);
            }
            crate::upkeep::mark(b, first, pal);
        }
        crate::civic::rooftop_collision(&spec, obs);
        crate::premises::forecourt_collision(&spec, obs);
        crate::flats::collision(&spec, obs);
        crate::lodge::collision(&spec, obs);
        crate::wharf::collision(&spec, obs);
        let mut o = house_obstacle(&spec);
        o.own_cx = (px / 1000.0).floor() as i32;
        o.own_cy = (py / 1000.0).floor() as i32;
        obs.push(o);
    }
}

// ---------------------------------------------------------------- organic towns

pub(crate) const LIFT_O_SHOULDER: f64 = 3.0;
pub(crate) const LIFT_O_ASPHALT: f64 = 5.0;
pub(crate) const LIFT_O_LOOSE: f64 = 2.0; // of a gravel road or a dirt track
const LIFT_O_DASH: f64 = 7.0;
pub(crate) const SHOULDER: f64 = KERB_W; // the kerb band beyond the asphalt (worldgen::organic::SHOULDER)
// a 16-gon around a point is circumscribed (its sides touch the circle), so that it covers the corner of a street's end
const DISC_K: f64 = 1.0196;
const DISC_COS: [f64; 16] = [1.0, 0.9238795325112867, 0.7071067811865476, 0.3826834323650898, 0.0, -0.3826834323650898, -0.7071067811865476, -0.9238795325112867, -1.0, -0.9238795325112867, -0.7071067811865476, -0.3826834323650898, 0.0, 0.3826834323650898, 0.7071067811865476, 0.9238795325112867];
const DISC_SIN: [f64; 16] = [0.0, 0.3826834323650898, 0.7071067811865476, 0.9238795325112867, 1.0, 0.9238795325112867, 0.7071067811865476, 0.3826834323650898, 0.0, -0.3826834323650898, -0.7071067811865476, -0.9238795325112867, -1.0, -0.9238795325112867, -0.7071067811865476, -0.3826834323650898];

// The part of the convex polygon `p` with a * x + b * y + c >= 0.
pub(crate) fn clip_plane(p: &[(f64, f64)], a: f64, bb: f64, c: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    let n = p.len();
    for k in 0..n {
        let s = p[k];
        let e = p[(k + 1) % n];
        let ds = a * s.0 + bb * s.1 + c;
        let de = a * e.0 + bb * e.1 + c;
        if ds >= 0.0 {
            out.push(s);
        }
        if (ds < 0.0 && de > 0.0) || (ds > 0.0 && de < 0.0) {
            let t = ds / (ds - de);
            out.push((s.0 + (e.0 - s.0) * t, s.1 + (e.1 - s.1) * t));
        }
    }
    out
}

// Is the point inside the convex polygon (either winding)?
fn inside_convex(p: &[(f64, f64)], x: f64, y: f64) -> bool {
    let n = p.len();
    let mut area = 0.0;
    for k in 0..n {
        let a = p[k];
        let c = p[(k + 1) % n];
        area += a.0 * c.1 - c.0 * a.1;
    }
    let sg = if area < 0.0 { -1.0 } else { 1.0 };
    for k in 0..n {
        let a = p[k];
        let c = p[(k + 1) % n];
        if sg * ((c.0 - a.0) * (y - a.1) - (c.1 - a.1) * (x - a.0)) < 0.0 {
            return false;
        }
    }
    true
}

// A patch of road surface of any convex shape (chunk-local game units): cut to the chunk, to each 100-unit cell of the terrain
// mesh and to each side of the cell's diagonal, and every piece laid exactly `lift` above the mesh (as road_quad does for the
// rectangles of the lattice). `mark`: remember the lift for whoever stands there (the 20-unit cells whose centre is inside).
pub fn road_poly(b: &mut Batch, hn: &[f32; 121], lifts: &mut Vec<u8>, poly: &[(f64, f64)], lift: f64, col: Color, mark: bool) {
    road_slope(b, hn, lifts, poly, lift, 0.0, 0.0, 0.0, 0.0, col, mark);
}

// The part of a chunk-local polygon inside the chunk.
pub(crate) fn clip_chunk(poly: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut p = clip_plane(poly, 1.0, 0.0, 0.0);
    p = clip_plane(&p, -1.0, 0.0, 1000.0);
    p = clip_plane(&p, 0.0, 1.0, 0.0);
    clip_plane(&p, 0.0, -1.0, 1000.0)
}

// Remembers the lift of a convex patch (already cut to the chunk) in the 20-unit cells whose centre is inside it.
pub(crate) fn mark_poly(lifts: &mut Vec<u8>, p: &[(f64, f64)], lift: f64) {
    if p.len() < 3 || lifts.len() != LIFT_N * LIFT_N {
        return;
    }
    let mut x0: f64 = 1.0e9;
    let mut x1: f64 = -1.0e9;
    let mut y0: f64 = 1.0e9;
    let mut y1: f64 = -1.0e9;
    for k in 0..p.len() {
        x0 = x0.min(p[k].0);
        x1 = x1.max(p[k].0);
        y0 = y0.min(p[k].1);
        y1 = y1.max(p[k].1);
    }
    if x1 - x0 < 0.01 || y1 - y0 < 0.01 {
        return;
    }
    let cell = 1000.0 / (LIFT_N as f64);
    let cx0 = ((x0 / cell).floor() as i32).max(0);
    let cx1 = ((x1 / cell).ceil() as i32).min(LIFT_N as i32);
    let cy0 = ((y0 / cell).floor() as i32).max(0);
    let cy1 = ((y1 / cell).ceil() as i32).min(LIFT_N as i32);
    for yy in cy0..cy1 {
        for xx in cx0..cx1 {
            let i = (yy as usize) * LIFT_N + (xx as usize);
            if (lifts[i] as f64) < lift && inside_convex(p, ((xx as f64) + 0.5) * cell, ((yy as f64) + 0.5) * cell) {
                lifts[i] = lift as u8;
            }
        }
    }
}

// As road_poly, with a lift that changes evenly across the patch: `lift` at (x0, y0), plus (gx, gy) a unit away.
pub(crate) fn road_slope(b: &mut Batch, hn: &[f32; 121], lifts: &mut Vec<u8>, poly: &[(f64, f64)], lift: f64, gx: f64, gy: f64, at_x: f64, at_y: f64, col: Color, mark: bool) {
    let p = clip_chunk(poly);
    if p.len() < 3 {
        return;
    }
    let mut x0: f64 = 1.0e9;
    let mut x1: f64 = -1.0e9;
    let mut y0: f64 = 1.0e9;
    let mut y1: f64 = -1.0e9;
    for k in 0..p.len() {
        x0 = x0.min(p[k].0);
        x1 = x1.max(p[k].0);
        y0 = y0.min(p[k].1);
        y1 = y1.max(p[k].1);
    }
    if x1 - x0 < 0.01 || y1 - y0 < 0.01 {
        return;
    }
    if mark {
        mark_poly(lifts, &p, lift);
    }
    let i0 = ((x0 / 100.0).floor() as i32).max(0).min(9);
    let i1 = (((x1 / 100.0).ceil() as i32) - 1).max(0).min(9);
    let j0 = ((y0 / 100.0).floor() as i32).max(0).min(9);
    let j1 = (((y1 / 100.0).ceil() as i32) - 1).max(0).min(9);
    for j in j0..j1 + 1 {
        for i in i0..i1 + 1 {
            let cx = (i as f64) * 100.0;
            let cy = (j as f64) * 100.0;
            let mut q: Vec<(f64, f64)> = Vec::new();
            for k in 0..p.len() {
                q.push(((p[k].0 - cx) / 100.0, (p[k].1 - cy) / 100.0));
            }
            q = clip_plane(&q, 1.0, 0.0, 0.0);
            q = clip_plane(&q, -1.0, 0.0, 1.0);
            q = clip_plane(&q, 0.0, 1.0, 0.0);
            q = clip_plane(&q, 0.0, -1.0, 1.0);
            if q.len() < 3 {
                continue;
            }
            let k = (j as usize) * 11 + (i as usize);
            let h00 = hn[k] as f64;
            let h10 = hn[k + 1] as f64;
            let h01 = hn[k + 11] as f64;
            let h11 = hn[k + 12] as f64;
            // a cell that is flat needs no cut along its diagonal
            let flat = (h00 + h11 - h10 - h01).abs() < 0.05;
            for side in 0..2 {
                if flat && side == 1 {
                    break;
                }
                let poly2 = if flat {
                    q.clone()
                } else if side == 0 {
                    clip_plane(&q, -1.0, -1.0, 1.0)
                } else {
                    clip_plane(&q, 1.0, 1.0, -1.0)
                };
                if poly2.len() < 3 {
                    continue;
                }
                let mut pts: Vec<Vec3> = Vec::new();
                for m in 0..poly2.len() {
                    let (u, v) = poly2[m];
                    let h = if side == 0 { h00 + u * (h10 - h00) + v * (h01 - h00) } else { h11 + (1.0 - u) * (h01 - h11) + (1.0 - v) * (h10 - h11) };
                    let up = gx * (cx + u * 100.0 - at_x) + gy * (cy + v * 100.0 - at_y);
                    pts.push(pt(cx + u * 100.0, h + lift + up, cy + v * 100.0));
                }
                let below = pts[0] + Vec3::new(0.0, -2.0, 0.0);
                for m in 1..pts.len() - 1 {
                    // skip slivers
                    if (pts[m] - pts[0]).cross(pts[m + 1] - pts[0]).length() < 1e-7 {
                        continue;
                    }
                    tri_pts(b, pts[0], pts[m], pts[m + 1], below, col);
                }
            }
        }
    }
}

// The four corners of a rectangle along (x1, y1)-(x2, y2), half width hw, chunk-local.
pub fn strip(x1: f64, y1: f64, x2: f64, y2: f64, hw: f64, ox: f64, oy: f64) -> Vec<(f64, f64)> {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let l = (dx * dx + dy * dy).sqrt();
    let nx = -dy / l * hw;
    let ny = dx / l * hw;
    vec![(x1 + nx - ox, y1 + ny - oy), (x2 + nx - ox, y2 + ny - oy), (x2 - nx - ox, y2 - ny - oy), (x1 - nx - ox, y1 - ny - oy)]
}

pub(crate) fn lift_of(road: u8) -> f64 {
    if road > PAVED { LIFT_O_LOOSE } else { LIFT_O_ASPHALT }
}

// One channel of worn paint: most of the paint, the rest the asphalt under it.
fn worn(paint: u8, under: u8) -> u8 {
    (((paint as u32) * 7 + (under as u32) * 3) / 10) as u8
}

// The streets, joints, centre dashes and gate stubs of the organic towns near a chunk. Layers: the kerb band (the street widened by
// 25 each side) at lift 3, the asphalt at lift 5, the dashes at lift 7; everything of a layer has one colour and one lift, so where
// pieces overlap (bends, junctions) the overlap is in one plane in one colour and shows nothing. In the richer look every road's surface
// is its own, so there the shapes are gathered first and each spot is laid once (paving.rs).
pub fn add_organic_roads(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], lifts: &mut Vec<u8>, cx: i32, cy: i32, detail: bool) {
    let mut pv = Paving::new();
    if pal.rich {
        organic_surfaces(b, &mut pv, ctx, pal, hn, lifts, cx, cy, detail);
    }
    pv.gathered();
    organic_surfaces(b, &mut pv, ctx, pal, hn, lifts, cx, cy, detail);
    gate_stubs(b, ctx, pal, hn, lifts, cx, cy, detail);
}

fn organic_surfaces(b: &mut Batch, pv: &mut Paving, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], lifts: &mut Vec<u8>, cx: i32, cy: i32, detail: bool) {
    let x_lo = (cx as f64) * 1000.0;
    let y_lo = (cy as f64) * 1000.0;
    let x_hi = x_lo + 1000.0;
    let y_hi = y_lo + 1000.0;
    let junctions = if pal.rich { street::organic_junctions(ctx, x_lo, y_lo) } else { Vec::new() };
    for k in 0..ctx.opieces.len() {
        let p = ctx.opieces[k];
        // (a road outside the towns may flare to a wider street at a gate)
        let m = p.hw + band_of(p.road) + 5.0 + if pal.rich { street::VERGE_W_ORG } else { 0.0 } + if p.road == STREET { 0.0 } else { 90.0 };
        if p.x1.min(p.x2) - m >= x_hi || p.x1.max(p.x2) + m < x_lo || p.y1.min(p.y2) - m >= y_hi || p.y1.max(p.y2) + m < y_lo {
            continue;
        }
        if pal.rich {
            street::organic_piece(b, pv, ctx, pal, hn, lifts, x_lo, y_lo, k, &junctions, detail);
        } else {
            if detail && p.road <= PAVED {
                b.mat = if p.road == STREET { MAT_CONCRETE } else { MAT_DIRT };
                road_poly(b, hn, lifts, &strip(p.x1, p.y1, p.x2, p.y2, p.hw + band_of(p.road), x_lo, y_lo), LIFT_O_SHOULDER, if p.road == STREET { pal.kerb } else { pal.apron }, true);
            }
            b.mat = if p.road <= PAVED { MAT_ASPHALT } else { MAT_DIRT };
            road_poly(b, hn, lifts, &strip(p.x1, p.y1, p.x2, p.y2, p.hw, x_lo, y_lo), lift_of(p.road), street::surface_colour(pal, p.road), true);
        }
        if detail && !pv.gathering && p.d1 > p.d0 {
            let dx = p.x2 - p.x1;
            let dy = p.y2 - p.y1;
            let l = (dx * dx + dy * dy).sqrt();
            let ux = dx / l;
            let uy = dy / l;
            // dashes 64 long every 192, centred in the stretch
            let span = p.d1 - p.d0;
            let n = (((span + 128.0) / 192.0).floor() as i32).max(1);
            let used = (n as f64) * 64.0 + ((n - 1) as f64) * 128.0;
            let start = p.d0 + (span - used) * 0.5;
            let (n, start) = if p.road == STREET { (n, start) } else { ((span / 192.0) as i32 + 2, ((p.along + p.d0) / 192.0).floor() * 192.0 - p.along) };
            for q in 0..n {
                let mut t0 = start + (q as f64) * 192.0;
                let mut t1 = t0 + 64.0;
                if p.road != STREET {
                    // outside the towns the row carries on from piece to piece
                    t0 = t0.max(p.d0);
                    t1 = t1.min(p.d1);
                    if t1 - t0 < 1.0 {
                        continue;
                    }
                }
                let at = street::start(b);
                b.mat = MAT_PAINT;
                // (a country road's paint is old: paler into its asphalt)
                let paint = if p.road == PAVED { Color::rgb(worn(pal.dash.r, pal.asphalt.r), worn(pal.dash.g, pal.asphalt.g), worn(pal.dash.b, pal.asphalt.b)) } else { pal.dash };
                road_poly(b, hn, lifts, &strip(p.x1 + ux * t0, p.y1 + uy * t0, p.x1 + ux * t1, p.y1 + uy * t1, 5.0, x_lo, y_lo), LIFT_O_DASH, paint, false);
                if pal.rich {
                    street::keep(b, at);
                }
            }
        }
    }
    for k in 0..ctx.onodes.len() {
        let n = ctx.onodes[k];
        let m = n.hw + SHOULDER + 5.0 + if pal.rich { street::VERGE_W_ORG } else { 0.0 };
        if n.x + m < x_lo || n.x - m >= x_hi || n.y + m < y_lo || n.y - m >= y_hi {
            continue;
        }
        for layer in 0..2 {
            if layer == 0 && (!detail || n.road > PAVED) {
                continue;
            }
            let e = if layer == 0 { band_of(n.road) } else { 0.0 };
            let lift = if layer == 0 { LIFT_O_SHOULDER } else { lift_of(n.road) };
            let col = if n.road == STREET && layer == 0 { pal.kerb } else if layer == 0 { pal.apron } else { street::surface_colour(pal, n.road) };
            let mut poly: Vec<(f64, f64)> = Vec::new();
            if n.kind == 1 {
                // the wedge on the outside of the bend, between the corners of the two pieces' ends
                let nax = -n.ay;
                let nay = n.ax;
                let nbx = -n.by;
                let nby = n.bx;
                let ha = n.hwa + e;
                let hb = n.hwb + e;
                let lax = n.x + nax * ha;
                let lay = n.y + nay * ha;
                let lbx = n.x + nbx * hb;
                let lby = n.y + nby * hb;
                let rax = n.x - nax * ha;
                let ray = n.y - nay * ha;
                let rbx = n.x - nbx * hb;
                let rby = n.y - nby * hb;
                // the wedge is on the outside of the turn: a turn toward the left normal has its gap on the right
                let turn = n.ax * n.by - n.ay * n.bx;
                if turn < 0.0 {
                    poly.push((n.x - x_lo, n.y - y_lo));
                    poly.push((lax - x_lo, lay - y_lo));
                    poly.push((lbx - x_lo, lby - y_lo));
                } else {
                    poly.push((n.x - x_lo, n.y - y_lo));
                    poly.push((rax - x_lo, ray - y_lo));
                    poly.push((rbx - x_lo, rby - y_lo));
                }
                if (poly[1].0 - poly[2].0).abs() + (poly[1].1 - poly[2].1).abs() < 0.5 {
                    continue;
                }
            } else {
                let r = (n.hw + e) * DISC_K;
                for q in 0..16 {
                    poly.push((n.x + r * DISC_COS[q] - x_lo, n.y + r * DISC_SIN[q] - y_lo));
                }
            }
            if pal.rich {
                street::organic_node(b, pv, ctx, pal, hn, lifts, x_lo, y_lo, k, &poly, layer);
                continue;
            }
            b.mat = if layer == 0 && n.road == STREET { MAT_CONCRETE } else if layer == 1 && n.road <= PAVED { MAT_ASPHALT } else { MAT_DIRT };
            road_poly(b, hn, lifts, &poly, lift, col, true);
        }
    }
}

// Gate stubs: the lattice road carried on from its last cell to where it meets the town (grid style: asphalt, kerbs, dashes).
fn gate_stubs(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], lifts: &mut Vec<u8>, cx: i32, cy: i32, detail: bool) {
    let x_lo = (cx as f64) * 1000.0;
    let y_lo = (cy as f64) * 1000.0;
    let x_hi = x_lo + 1000.0;
    let y_hi = y_lo + 1000.0;
    let o = OMT as f64;
    for k in 0..ctx.ostubs.len() {
        let g = ctx.ostubs[k];
        let ex = (g.kx as f64) * o;
        let ey = (g.ky as f64) * o;
        let len = ((g.gx - ex) * (g.gx - ex) + (g.gy - ey) * (g.gy - ey)).sqrt();
        if len < 1.0 {
            continue;
        }
        if ex.max(g.gx) + REACH < x_lo || ex.min(g.gx) - REACH >= x_hi || ey.max(g.gy) + REACH < y_lo || ey.min(g.gy) - REACH >= y_hi {
            continue;
        }
        let dx = (g.gx - ex) / len;
        let dy = (g.gy - ey) / len;
        let steps = ((len / STEP).ceil() as i32).max(1);
        let mut run = street::Run::new(ex, ey, dx, dy, CURB_IN);
        // (it begins where the junction square of its last cell ends, as the lattice roads do)
        let from = if open_node(ctx, g.kx, g.ky) { HALF } else { 0.0 };
        if from > 0.0 {
            run.f0 = HALF;
        }
        run.f1 = len;
        for st in 0..steps {
            let t0 = ((st as f64) * STEP).max(from);
            let t1 = (((st + 1) as f64) * STEP).min(len);
            if t1 - t0 < 0.01 {
                continue;
            }
            let at = street::start(b);
            b.mat = if pal.rich { MAT_STREET } else { MAT_ASPHALT };
            road_quad(b, hn, lifts, x_lo, y_lo, ex, ey, dx, dy, t0, t1, -CURB_IN, CURB_IN, LIFT_ASPHALT, pal.asphalt);
            if pal.rich {
                street::data_road(b, at, x_lo, y_lo, &run, &Vec::new());
            }
            if detail {
                let at = street::start(b);
                b.mat = if pal.rich { MAT_KERB } else { MAT_CONCRETE };
                road_quad(b, hn, lifts, x_lo, y_lo, ex, ey, dx, dy, t0, t1, CURB_IN, HALF, LIFT_KERB, pal.kerb);
                road_quad(b, hn, lifts, x_lo, y_lo, ex, ey, dx, dy, t0, t1, -HALF, -CURB_IN, LIFT_KERB, pal.kerb);
                if pal.rich {
                    street::data_kerb(b, at, x_lo, y_lo, &run, street::KERB_BAND);
                    street::lattice_edges(b, pal, hn, x_lo, y_lo, ex, ey, dx, dy, t0, t1);
                }
            }
            if detail && st % 2 == 0 && t1 - t0 >= STEP - 0.5 {
                let at = street::start(b);
                b.mat = MAT_PAINT;
                road_quad(b, hn, lifts, x_lo, y_lo, ex, ey, dx, dy, t0 + 16.0, t1 - 16.0, -5.0, 5.0, LIFT_DASH, pal.dash);
                if pal.rich {
                    street::keep(b, at);
                }
            }
        }
    }
}
