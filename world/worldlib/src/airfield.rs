// airfield - the geometry of an airfield (worldgen::airfield has where it is and how the terrain is levelled for it): the runway and
// apron as surface layers that follow the terrain mesh exactly like roads (town::road_poly), centre dashes and threshold bars, the
// white edge markers every 50 m, the hangar, the control tower and the windsock, and the dirt track to the nearest road. Layers (lift above the mesh):
// runway and track 3, apron 4, markings 6; the roads of towns are at 5 and above, and no layer shares a plane with another.
// Both variants of a chunk get all of it: every item is large, flat and high in contrast (the door, the markings, the windsock), so
// one that only the detailed chunks had would appear at the detail radius (480 m); it costs a few hundred triangles on the few
// chunks of an airfield.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_ASPHALT, MAT_DIRT, MAT_GLASS, MAT_LIT, MAT_PAINT, MAT_PLASTER, MAT_SHINGLE, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::airfield::{Airfield, HALF_LEN, HALF_WID};
use worldgen::terrain::Ctx;

use crate::chunk::surf;
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_BOX, KIND_POLE, RIDGE_U};
use crate::shapes::{pt, prism, quad_pts, tri_pts};
use crate::housewalk::HouseWalk;
use crate::oldbase;
use crate::sites::{self, Ask};
use crate::town::{road_poly, strip, weathered, Frame, HouseSpec};

const LIFT_RUNWAY: f64 = 3.0;
const LIFT_APRON: f64 = 4.0;
const LIFT_TRACK: f64 = 3.0;
const LIFT_MARK: f64 = 6.0;
const TRACK_HW: f64 = 60.0; // a 4 m wide dirt track

// The paint on the runway, sized as on a real one of 40 m (UK RA 3514, ICAO Annex 14): a centre line 0.45 m wide of dashes and gaps of 30 m,
// and at each end, 6 m in, ten bars of 1.7 x 30 m that reach to 3 m from the edges, with gaps as wide as a bar and a double one in the middle.
const DASH_HW: f64 = 7.5;
const DASH_LEN: f64 = 1000.0;
const DASHES: i32 = 8;
const BAR_W: f64 = 56.0;
const BAR_LEN: f64 = 1000.0;
const BAR_IN: f64 = 200.0; // from the runway's end
const BARS_A_SIDE: i32 = 5; // on each side of the centre line, at each end
const MARKER_STEP: f64 = HALF_LEN * 2.0 / 12.0; // 50 m
pub const HANGAR_WALL: f64 = 200.0;
pub const HANGAR_RISE: f64 = 120.0;
pub const POLE_H: f64 = 330.0;

// The control tower: square boxes on top of each other, each (foot above the tower's floor, height, half width) in game units. The shaft
// is white, orange and white, the last box the glazed cab; 31 m in all, over any tree. Each is a box that a record of farhouses.rs can
// hold exactly (heights 100, 190 or 280; widths 320 + 32 k), so the tower seen from afar has the outline of this one.
pub const TOWER: [[f64; 3]; 4] = [[0.0, 280.0, 160.0], [280.0, 280.0, 160.0], [560.0, 280.0, 160.0], [840.0, 190.0, 208.0]];
pub const TOWER_CAB: usize = 3;
pub const TOWER_TOP: f64 = 1030.0;
pub const TOWER_RISE: f64 = 6.0; // the slab of its flat roof
pub const TOWER_ROOF: usize = 1; // the roof's place in the palette
const TOWER_MAST: f64 = 170.0;

// The colour of a box of the tower.
pub fn tower_paint(pal: &Pal, k: usize) -> Color {
    if k == TOWER_CAB {
        pal.hex(0x2c4454) // dark glass (tree.vert knows it by its red, under 0.25, where every wall of a house is lighter)
    } else if k == 1 {
        pal.sock
    } else {
        pal.marker
    }
}

// The tower's boxes with their colours, as it is drawn from afar: the richer look has narrower bands and a lower cab, under a plant room.
pub fn tower_boxes(pal: &Pal) -> Vec<([f64; 3], Color)> {
    if pal.rich {
        return oldbase::tower_boxes(pal);
    }
    let mut out = Vec::new();
    for k in 0..TOWER.len() {
        out.push((TOWER[k], tower_paint(pal, k)));
    }
    out
}

// The painted strips of every runway in its own frame, each (from u, to u, the middle's v, half width): the centre line's dashes, spread
// evenly about the middle, and the threshold bars. Near and far (farroads.rs) draw these.
pub fn markings() -> Vec<[f64; 4]> {
    let mut out: Vec<[f64; 4]> = Vec::new();
    for k in 0..DASHES {
        let u = ((2 * k - DASHES) as f64 + 0.5) * DASH_LEN;
        out.push([u, u + DASH_LEN, 0.0, DASH_HW]);
    }
    let near = HALF_LEN - BAR_IN;
    for q in 0..BARS_A_SIDE {
        let v = ((2 * q) as f64 + 1.5) * BAR_W;
        for s in [-1.0, 1.0] {
            out.push([-near, -near + BAR_LEN, s * v, BAR_W * 0.5]);
            out.push([near - BAR_LEN, near, s * v, BAR_W * 0.5]);
        }
    }
    out
}

// A rectangle of the runway frame as a chunk-local polygon (u0..u1 along the runway, v0..v1 across it).
fn rect_poly(af: &Airfield, u0: f64, u1: f64, v0: f64, v1: f64, ox: f64, oy: f64) -> Vec<(f64, f64)> {
    let a = af.world(u0, v0);
    let b = af.world(u1, v0);
    let c = af.world(u1, v1);
    let d = af.world(u0, v1);
    vec![(a.0 - ox, a.1 - oy), (b.0 - ox, b.1 - oy), (c.0 - ox, c.1 - oy), (d.0 - ox, d.1 - oy)]
}

// A small upright box, centre (x, y) chunk-local, half sizes hx along (ax, ay) and hy across, from `base` up `h`.
fn add_box(b: &mut Batch, x: f64, y: f64, base: f64, hx: f64, hy: f64, h: f64, ax: f64, ay: f64, col: Color) {
    let bx = -ay;
    let by = ax;
    let mut cx = [0.0f64; 4];
    let mut cy = [0.0f64; 4];
    let s = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    for i in 0..4 {
        cx[i] = x + ax * hx * s[i][0] + bx * hy * s[i][1];
        cy[i] = y + ay * hx * s[i][0] + by * hy * s[i][1];
    }
    let inside = pt(x, base + h * 0.5, y);
    for i in 0..4 {
        let j = (i + 1) % 4;
        quad_pts(b, pt(cx[i], base, cy[i]), pt(cx[j], base, cy[j]), pt(cx[j], base + h, cy[j]), pt(cx[i], base + h, cy[i]), inside, col);
    }
    quad_pts(b, pt(cx[0], base + h, cy[0]), pt(cx[1], base + h, cy[1]), pt(cx[2], base + h, cy[2]), pt(cx[3], base + h, cy[3]), inside, col);
}

// Is a point inside the chunk (world coordinates against its square)?
fn in_chunk(x: f64, y: f64, x_lo: f64, y_lo: f64) -> bool {
    x >= x_lo && x < x_lo + 1000.0 && y >= y_lo && y < y_lo + 1000.0
}

// Is a point within `m` of the chunk square?
fn near_chunk(x: f64, y: f64, x_lo: f64, y_lo: f64, m: f64) -> bool {
    x >= x_lo - m && x < x_lo + 1000.0 + m && y >= y_lo - m && y < y_lo + 1000.0 + m
}

// The hangar: a box with a gabled roof, the big door on the side that faces the runway. Also its collision volume.
fn hangar_obstacle(af: &Airfield) -> Obstacle {
    let h = af.hangar();
    let c = af.world(h[0], h[1]);
    let mut o = Obstacle::new(KIND_BOX);
    o.x = c.0;
    o.y = c.1;
    o.ux = af.dx;
    o.uy = af.dy;
    o.hu = h[2];
    o.hv = h[3];
    o.z0 = af.alt - 10.0;
    o.top = af.alt + HANGAR_WALL;
    o.rise = HANGAR_RISE;
    o.ridge = RIDGE_U;
    o
}

// The hangar and the tower as buildings one can walk into (sites.rs), their fronts towards the runway.
fn hangar_spec(af: &Airfield) -> HouseSpec {
    let h = af.hangar();
    let c = af.world(h[0], h[1]);
    let d = af.park_dir();
    sites::hangar_spec(c.0, c.1, d.0, d.1, h[2], h[3], af.alt)
}

fn tower_spec(af: &Airfield, t: &[f64; 4]) -> HouseSpec {
    let c = af.world(t[0], t[1]);
    let d = af.park_dir();
    sites::control_spec(c.0, c.1, d.0, d.1, t[2], af.alt)
}

// Those of them that the chunk draws.
pub fn add_lots(ctx: &Ctx, cx: i32, cy: i32, out: &mut Vec<HouseSpec>) {
    let (x_lo, y_lo) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
    for k in 0..ctx.air.len() {
        let af = ctx.air[k];
        let s = hangar_spec(&af);
        if in_chunk(s.lcx, s.lcy, x_lo, y_lo) {
            out.push(s);
        }
        if let Some(t) = af.tower(&ctx.air) {
            let s = tower_spec(&af, &t);
            if in_chunk(s.lcx, s.lcy, x_lo, y_lo) {
                out.push(s);
            }
        }
        if af.fenced {
            crate::airbase::add_lots(ctx, &af, x_lo, y_lo, out);
        }
    }
}

fn add_hangar(b: &mut Batch, ctx: &Ctx, af: &Airfield, pal: &Pal, ox: f64, oy: f64, ask: &Ask, open: &mut Vec<HouseWalk>) {
    let spec = hangar_spec(af);
    let roomy = ask.houses && sites::add_hangar(b, ctx, pal, ox, oy, &spec, ask, open);
    let h = af.hangar();
    let floor = af.alt - 10.0;
    let top = af.alt + HANGAR_WALL;
    // corners in order back-left, back-right, front-right, front-left, with the back at -side (away from the runway)
    let s = af.side;
    let uv = [[-h[2], s * h[3]], [h[2], s * h[3]], [h[2], -s * h[3]], [-h[2], -s * h[3]]];
    let mut cx = [0.0f64; 4];
    let mut cy = [0.0f64; 4];
    for i in 0..4 {
        let w = af.world(h[0] + uv[i][0], h[1] + uv[i][1]);
        cx[i] = w.0 - ox;
        cy[i] = w.1 - oy;
    }
    let mid = af.world(h[0], h[1]);
    let inside = pt(mid.0 - ox, (floor + top) * 0.5, mid.1 - oy);
    let wall = pal.walls[1];
    let roof = pal.roofs[1];
    let was = b.grain;
    let byte = weathered(pal, &spec, top + HANGAR_RISE);
    b.grain = byte;
    for i in 0..4 {
        if roomy {
            break;
        }
        let j = (i + 1) % 4;
        b.mat = sites::hangar_skin(pal);
        quad_pts(b, pt(cx[i], floor, cy[i]), pt(cx[j], floor, cy[j]), pt(cx[j], top, cy[j]), pt(cx[i], top, cy[i]), inside, wall);
    }
    b.grain = was;
    // the gabled roof: the ridge runs along the runway (u), from the middle of the left end to the middle of the right end
    let mut pxs = [Vec3::ZERO; 4];
    let mut mids = [Vec3::ZERO; 4];
    for i in 0..4 {
        let j = (i + 1) % 4;
        pxs[i] = pt(cx[i], top, cy[i]);
        mids[i] = pt((cx[i] + cx[j]) * 0.5, top + HANGAR_RISE, (cy[i] + cy[j]) * 0.5);
    }
    b.mat = MAT_TILE;
    quad_pts(b, pxs[0], pxs[1], mids[1], mids[3], inside, roof);
    b.mat = MAT_TILE;
    quad_pts(b, pxs[2], pxs[3], mids[3], mids[1], inside, roof);
    b.grain = byte;
    tri_pts(b, pxs[3], pxs[0], mids[3], inside, wall);
    tri_pts(b, pxs[1], pxs[2], mids[1], inside, wall);
    b.grain = was;
    if ask.houses {
        sites::hangar_front(b, pal, ox, oy, &spec, ask, !roomy);
        return;
    }
    // the big door on the front wall (edge 2, a hair in front of it), 20 m wide, 4.5 m high
    let door_hw = h[2] * 0.7;
    let a = af.world(h[0] - door_hw, h[1] - s * (h[3] + 2.0));
    let c = af.world(h[0] + door_hw, h[1] - s * (h[3] + 2.0));
    b.mat = MAT_WOOD;
    quad_pts(b, pt(a.0 - ox, floor + 10.0, a.1 - oy), pt(c.0 - ox, floor + 10.0, c.1 - oy), pt(c.0 - ox, floor + 160.0, c.1 - oy), pt(a.0 - ox, floor + 160.0, a.1 - oy), inside, pal.door);
}

// The tower's collision volume: its shaft up to the roof (the cab stands out 1.4 m round it, over a walker's head).
fn tower_obstacle(af: &Airfield, t: &[f64; 4]) -> Obstacle {
    let c = af.world(t[0], t[1]);
    let mut o = Obstacle::new(KIND_BOX);
    o.x = c.0;
    o.y = c.1;
    o.ux = af.dx;
    o.uy = af.dy;
    o.hu = t[2];
    o.hv = t[3];
    o.z0 = af.alt - 10.0;
    o.top = o.z0 + TOWER_TOP;
    o.rise = TOWER_RISE;
    o
}

// The control tower: its boxes (TOWER), white posts and a sill round the cab's glass, a door that faces the runway, and a mast.
fn add_tower(b: &mut Batch, ctx: &Ctx, af: &Airfield, t: &[f64; 4], pal: &Pal, ox: f64, oy: f64, ask: &Ask, open: &mut Vec<HouseWalk>) {
    let spec = tower_spec(af, t);
    let roomy = ask.houses && sites::add_control(b, ctx, pal, ox, oy, &spec, ask, open);
    if pal.rich {
        let fr = Frame { x: spec.lcx - ox, y: spec.lcy - oy, fx: spec.fx, fy: spec.fy };
        if !roomy {
            oldbase::tower_closed(b, &fr, pal, &spec, ask.inner);
            sites::control_front(b, pal, ox, oy, &spec, ask);
        }
        oldbase::tower_dress(b, &fr, pal, &spec, roomy || ask.inner);
        return;
    }
    if roomy {
        tower_roof(b, af, t, pal, ox, oy);
        return;
    }
    let mid = af.world(t[0], t[1]);
    let x = mid.0 - ox;
    let y = mid.1 - oy;
    let floor = af.alt - 10.0;
    for k in 0..TOWER.len() {
        let q = TOWER[k];
        // the cab's glass is lit by night, as the windows of a house with somebody at home
        b.mat = if k == TOWER_CAB { MAT_GLASS + MAT_LIT } else { MAT_PLASTER };
        add_box(b, x, y, floor + q[0], q[2], q[2], q[1], af.dx, af.dy, tower_paint(pal, k));
    }
    let cab = TOWER[TOWER_CAB];
    let foot = floor + cab[0];
    let h = cab[2];
    b.mat = MAT_PLASTER;
    // the cab's floor, seen from the ground, with the sill round it
    let under = pt(x, foot + 100.0, y);
    let mut ring = [Vec3::ZERO; 4];
    let s = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    for i in 0..4 {
        let c = af.world(t[0] + (h + 6.0) * s[i][0], t[1] + (h + 6.0) * s[i][1]);
        ring[i] = pt(c.0 - ox, foot, c.1 - oy);
    }
    quad_pts(b, ring[0], ring[1], ring[2], ring[3], under, pal.marker);
    for i in 0..4 {
        // along the i-th side: a sill 36 high and 3 in front of the glass, and at its corner and its thirds a post
        let e = if i % 2 == 0 { (1.0, 0.0) } else { (0.0, 1.0) };
        let out = if i < 2 { 1.0 } else { -1.0 };
        let c = af.world(t[0] + out * e.1 * h, t[1] + out * e.0 * h);
        add_box(b, c.0 - ox, c.1 - oy, foot, if i % 2 == 0 { h + 3.0 } else { 3.0 }, if i % 2 == 0 { 3.0 } else { h + 3.0 }, 36.0, af.dx, af.dy, pal.marker);
        for m in 0..3 {
            let w = -h + (m as f64) * h * 2.0 / 3.0;
            let p = af.world(t[0] + out * (e.1 * h + e.0 * w), t[1] + out * (e.0 * h - e.1 * w));
            add_box(b, p.0 - ox, p.1 - oy, foot, 6.0, 6.0, cab[1], af.dx, af.dy, pal.marker);
        }
    }
    tower_roof(b, af, t, pal, ox, oy);
    if ask.houses {
        sites::control_front(b, pal, ox, oy, &spec, ask);
        return;
    }
    // the door
    let v = t[1] - af.side * (t[3] + 2.0);
    let a = af.world(t[0] - 32.0, v);
    let c = af.world(t[0] + 32.0, v);
    let inside = pt(x, floor + 40.0, y);
    b.mat = MAT_WOOD;
    quad_pts(b, pt(a.0 - ox, floor + 10.0, a.1 - oy), pt(c.0 - ox, floor + 10.0, c.1 - oy), pt(c.0 - ox, floor + 78.0, c.1 - oy), pt(a.0 - ox, floor + 78.0, a.1 - oy), inside, pal.door);
}

// The roof's slab, and the mast on it.
fn tower_roof(b: &mut Batch, af: &Airfield, t: &[f64; 4], pal: &Pal, ox: f64, oy: f64) {
    let mid = af.world(t[0], t[1]);
    let (x, y) = (mid.0 - ox, mid.1 - oy);
    let top = af.alt - 10.0 + TOWER_TOP;
    let h = TOWER[TOWER_CAB][2] + 4.0;
    b.mat = MAT_SHINGLE;
    add_box(b, x, y, top, h, h, TOWER_RISE, af.dx, af.dy, pal.roofs[TOWER_ROOF]);
    b.mat = MAT_PLAIN;
    prism(b, x, y, top + TOWER_RISE, 5.0, TOWER_MAST, 4, true, pal.sock);
}

// The foot of the windsock's pole in chunk (cx, cy), if one stands there.
pub fn sock_foot(ctx: &Ctx, cx: i32, cy: i32) -> Option<[f64; 3]> {
    for k in 0..ctx.air.len() {
        let p = ctx.air[k].pole_pos();
        if in_chunk(p.0, p.1, (cx as f64) * 1000.0, (cy as f64) * 1000.0) {
            return Some([p.0, p.1, ctx.air[k].alt]);
        }
    }
    None
}

// The windsock: a pole with three tapering bands (orange, white, orange) streaming downwind.
fn add_sock(b: &mut Batch, af: &Airfield, pal: &Pal, x: f64, y: f64, base: f64) {
    if pal.rich {
        crate::windsock::mast(b, pal, x, y, base, POLE_H); // the sock itself moves (windsock.rs)
        return;
    }
    // the pole
    b.mat = MAT_PLAIN;
    prism(b, x, y, base, 5.0, POLE_H, 4, false, pal.marker);
    // the sock: a light breeze along the runway's axis, three bands narrowing downwind and drooping a little
    let wx = af.dx * 0.8;
    let wy = af.dy * 0.8;
    let nx = -wy / 0.8;
    let ny = wx / 0.8;
    let top = base + POLE_H - 20.0;
    let radii = [40.0, 31.0, 22.0, 14.0];
    let sides = 6;
    let mut rings: Vec<Vec<Vec3>> = Vec::new();
    for r in 0..4 {
        let along = (r as f64) * 75.0;
        let drop = (r as f64) * (r as f64) * 3.0;
        let cx = x + wx * along;
        let cy = y + wy * along;
        let cz = top - drop;
        let mut ring: Vec<Vec3> = Vec::new();
        for k in 0..sides {
            let a = (k as f32) * (6.2831855 / (sides as f32));
            let ca = cos(a) as f64;
            let sa = sin(a) as f64;
            ring.push(pt(cx + nx * radii[r] * ca, cz + radii[r] * sa, cy + ny * radii[r] * ca));
        }
        rings.push(ring);
    }
    for r in 0..3 {
        let col = if r == 1 { pal.marker } else { pal.sock };
        let mid = pt(x + wx * ((r as f64) * 75.0 + 37.0), top - ((r as f64) * (r as f64) * 3.0 + 4.0), y + wy * ((r as f64) * 75.0 + 37.0));
        for k in 0..sides {
            let k1 = (k + 1) % sides;
            quad_pts(b, rings[r][k], rings[r][k1], rings[r + 1][k1], rings[r + 1][k], mid, col);
        }
    }
}

// The tower, if the chunk at (x_lo, y_lo) draws it.
fn tower_here(b: &mut Batch, ctx: &Ctx, af: &Airfield, t: &[f64; 4], pal: &Pal, x_lo: f64, y_lo: f64, ask: &Ask, open: &mut Vec<HouseWalk>) {
    let c = af.world(t[0], t[1]);
    if in_chunk(c.0, c.1, x_lo, y_lo) {
        let first = b.colors.len();
        let own = crate::upkeep::own(pal, c.0, c.1);
        let pal = own.as_ref().unwrap_or(pal);
        add_tower(b, ctx, af, t, pal, x_lo, y_lo, ask, open);
        crate::upkeep::mark(b, first, pal);
    }
}

// The hangar, the same way.
fn hangar_here(b: &mut Batch, ctx: &Ctx, af: &Airfield, pal: &Pal, x_lo: f64, y_lo: f64, ask: &Ask, open: &mut Vec<HouseWalk>) {
    let h = af.hangar();
    let c = af.world(h[0], h[1]);
    if in_chunk(c.0, c.1, x_lo, y_lo) {
        let first = b.colors.len();
        let own = crate::upkeep::own(pal, c.0, c.1);
        let pal = own.as_ref().unwrap_or(pal);
        add_hangar(b, ctx, af, pal, x_lo, y_lo, ask, open);
        crate::upkeep::mark(b, first, pal);
    }
}

// The airfields' buildings that chunk (cx, cy) draws, without their surfaces, fences and yard things (farbuildings.rs).
pub fn add_buildings(b: &mut Batch, ctx: &Ctx, pal: &Pal, cx: i32, cy: i32, ask: &Ask, open: &mut Vec<HouseWalk>) {
    let (x_lo, y_lo) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
    for k in 0..ctx.air.len() {
        let af = ctx.air[k];
        if let Some(t) = af.tower(&ctx.air) {
            tower_here(b, ctx, &af, &t, pal, x_lo, y_lo, ask, open);
        }
        hangar_here(b, ctx, &af, pal, x_lo, y_lo, ask, open);
        crate::airbase::add_huts(b, ctx, &af, pal, x_lo, y_lo, ask, open);
    }
}

// Adds what the airfields near the chunk put in it: surfaces, markings, buildings; `obs` gets the hangar, the tower and the pole of every
// airfield within reach (so that the chunk's collision knows what overhangs it from the next chunk).
pub fn add_airfields(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], lifts: &mut Vec<u8>, obs: &mut Vec<Obstacle>, cx: i32, cy: i32, ask: &Ask, open: &mut Vec<HouseWalk>) {
    let x_lo = (cx as f64) * 1000.0;
    let y_lo = (cy as f64) * 1000.0;
    let mx = x_lo + 500.0;
    let my = y_lo + 500.0;
    for k in 0..ctx.air.len() {
        let af = ctx.air[k];
        let ap = af.apron();
        let hg = af.hangar();
        let hgc = af.world(hg[0], hg[1]);
        if near_chunk(hgc.0, hgc.1, x_lo, y_lo, 1500.0) {
            let mut o = hangar_obstacle(&af);
            if ask.houses {
                sites::name(&mut o, &hangar_spec(&af));
            }
            obs.push(o);
        }
        if let Some(t) = af.tower(&ctx.air) {
            let c = af.world(t[0], t[1]);
            if near_chunk(c.0, c.1, x_lo, y_lo, 500.0) {
                let mut o = tower_obstacle(&af, &t);
                if ask.houses {
                    sites::name(&mut o, &tower_spec(&af, &t));
                }
                obs.push(o);
            }
            tower_here(b, ctx, &af, &t, pal, x_lo, y_lo, ask, open);
        }
        let pole = af.pole_pos();
        if near_chunk(pole.0, pole.1, x_lo, y_lo, 100.0) {
            obs.push(Obstacle::circle(KIND_POLE, pole.0, pole.1, 8.0, af.alt, af.alt + POLE_H));
        }
        // the runway and the apron
        if af.footprint_distance(mx, my) < 1000.0 {
            let rw = rect_poly(&af, -HALF_LEN, HALF_LEN, -HALF_WID, HALF_WID, x_lo, y_lo);
            b.mat = MAT_ASPHALT;
            road_poly(b, hn, lifts, &rw, LIFT_RUNWAY, pal.runway, true);
            let aw = rect_poly(&af, ap[0] - ap[2], ap[0] + ap[2], ap[1] - ap[3], ap[1] + ap[3], x_lo, y_lo);
            b.mat = MAT_DIRT;
            road_poly(b, hn, lifts, &aw, LIFT_APRON, pal.apron, true);
            b.mat = MAT_PAINT;
            for m in markings().iter() {
                road_poly(b, hn, lifts, &rect_poly(&af, m[0], m[1], m[2] - m[3], m[2] + m[3], x_lo, y_lo), LIFT_MARK, pal.marker, false);
            }
            // white edge markers every 50 m
            b.mat = MAT_PLAIN;
            for q in 0..13 {
                for side in 0..2 {
                    let v = if side == 0 { HALF_WID + 90.0 } else { -HALF_WID - 90.0 };
                    let p = af.world(-HALF_LEN + (q as f64) * MARKER_STEP, v);
                    if in_chunk(p.0, p.1, x_lo, y_lo) {
                        let lx = p.0 - x_lo;
                        let ly = p.1 - y_lo;
                        let g = surf(hn, lx, ly);
                        add_box(b, lx, ly, g, 18.0, 18.0, 36.0, af.dx, af.dy, pal.marker);
                    }
                }
            }
        }
        // the track
        let m = if ctx.organic { 1 } else { 0 };
        if af.has_track[m] {
            let t = af.track[m];
            let d = af.track_distance(ctx.organic, mx, my);
            if d < 1000.0 {
                b.mat = MAT_DIRT;
                road_poly(b, hn, lifts, &strip(t[0], t[1], t[2], t[3], TRACK_HW, x_lo, y_lo), LIFT_TRACK, pal.track, true);
            }
        }
        // the hangar and the windsock
        hangar_here(b, ctx, &af, pal, x_lo, y_lo, ask, open);
        if in_chunk(pole.0, pole.1, x_lo, y_lo) {
            add_sock(b, &af, pal, pole.0 - x_lo, pole.1 - y_lo, af.alt);
        }
    }
}
