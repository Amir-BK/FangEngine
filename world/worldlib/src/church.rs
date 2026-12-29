// church - the village church of the towns and larger villages (docs/design/church.md), a house of wharf.rs: a plain plastered nave with
// its gable to the street, and over the front door a square tower. Through the door and the tower's foot one comes into the nave; a
// ladder leads up to the organ loft over the entrance, and from the loft another up inside the tower to the bell, where one looks out
// through four arches. The choir is a step up at the far end, the sacristy beside it with a door of its own.
//
// Places are the plan's, in units: x along the front, y from the back wall to the front. What is drawn is church_looks.rs, the graves
// beside it churchyard.rs.

use fang::batch::Batch;
use fang::color::Color;
use survival::item::{self, ItemId};
use worldgen::civic::CHURCH;
use worldgen::furnish::{Piece, COUNTER, DRESSER, WARDROBE};
use worldgen::houseplan::{HousePlan, OPEN_BACK, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW};

use crate::church_looks;
use crate::civic::SERVICE;
use crate::gfx::Pal;
use crate::housewalk::{to_local, to_world, Block, HouseWalk, GROUND_UP, OUTER_T};
use crate::ladders::Mount;
use crate::obstacle::{Obstacle, KIND_BOX};
use crate::outposts::Piece as FarPiece;
use crate::town::{Frame, HouseSpec};
use crate::upkeep;
use crate::wharf::{self, block, piece, Make};

// (kinds of rooms of its own: SERVICE + 40 to 44)
pub const NAVE: u8 = SERVICE + 40;
pub const PORCH: u8 = SERVICE + 41;
pub const SACRISTY: u8 = SERVICE + 42;
pub const LOFT: u8 = SERVICE + 43;
pub const BELFRY: u8 = SERVICE + 44;

pub const WIDE: f64 = 352.0;
pub const DEEP_LEAST: f64 = 480.0;
pub const DEEP_MOST: f64 = 560.0;
pub const WALL_HIGH: f64 = 200.0; // the nave's one storey
pub const RISE: f64 = 176.0; // of its roof over the walls

// The tower: square, in the middle of the front and flush with it.
pub const TOWER_X0: f64 = 96.0;
pub const TOWER_X1: f64 = 256.0;
pub const TOWER_DEEP: f64 = 160.0;
pub const TOWER_T: f64 = 12.0;
pub const BELFRY_UP: f64 = 412.0; // the belfry's floor over the base, just above the ridge
pub const TOWER_HIGH: f64 = 520.0; // the walls' top over the base
pub const HELMET_TOP: f64 = 680.0;
pub const CROSS_TOP: f64 = 740.0;

pub const LOFT_UP: f64 = 108.0; // the organ loft's floor over the nave's
pub const LOFT_T: f64 = 8.0;
pub const LOFT_DEEP: f64 = 216.0; // from the front: the tower and a gallery behind it
pub const DECK_DEEP: f64 = 84.0; // the belfry's floor reaches so far from the front; behind it the ladder comes up
pub const ARCH_HALF: f64 = 26.0; // the doorways of the tower's back wall
pub const ARCH_UP: f64 = 84.0;
pub const LOFT_ARCH_UP: f64 = 80.0;
pub const SILL: f64 = 30.0; // the belfry's openings over its floor
pub const OPEN_UP: f64 = 92.0;
pub const OPEN_HALF: f64 = 24.0;
const HOLDS: f64 = 60.0; // how high over its floor an edge holds a walker (ladders.rs)

// The sacristy's walls: in the back corner at the far end of x.
pub const SACRISTY_X: f64 = 248.0;
pub const SACRISTY_Y: f64 = 116.0;

pub const PLASTER: u32 = 0xd6d0bc;

pub fn is(civic: u8) -> bool {
    civic == CHURCH
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    s.storeys = 1;
    s.pitched = true;
    s.ridge_lat = false;
    s.w = WIDE;
    s.d = (s.d.min(DEEP_MOST) / wharf::CELL).floor().max(DEEP_LEAST / wharf::CELL) * wharf::CELL;
    s
}

pub fn storey(civic: u8) -> Option<f64> {
    if is(civic) { Some(WALL_HIGH) } else { None }
}

pub fn wall_colour(pal: &Pal, _s: &HouseSpec) -> Color {
    pal.hex(PLASTER)
}

pub fn wall_material(_s: &HouseSpec) -> u8 {
    crate::mats::MAT_PLASTER
}

pub fn rise(_s: &HouseSpec) -> Option<f64> {
    Some(RISE)
}

// Where the choir's step is, from the back wall.
pub fn choir(s: &HouseSpec) -> f64 {
    (s.d / 24.0).floor() * 8.0
}

// Where the loft begins.
pub fn loft_edge(s: &HouseSpec) -> f64 {
    s.d - LOFT_DEEP
}

pub fn plan(s: &HouseSpec) -> HousePlan {
    let (cw, ch) = wharf::cells(s);
    let (w, h) = (cw as f64, ch as f64);
    let (sx, sy) = (SACRISTY_X / wharf::CELL, SACRISTY_Y / wharf::CELL);
    let (tx0, tx1, ty) = (TOWER_X0 / wharf::CELL, TOWER_X1 / wharf::CELL, h - TOWER_DEEP / wharf::CELL);
    let mid = s.w * 0.5;
    let mut m = Make::new();
    m.room(NAVE, vec![[0.0, 0.0, sx, sy], [0.0, sy, w, ty], [0.0, ty, tx0, h], [tx1, ty, w, h]]);
    m.room(PORCH, vec![[tx0, ty, tx1, h]]);
    m.room(SACRISTY, vec![[sx, 0.0, w, sy]]);
    m.wall(false, sx, 0.0, sy);
    m.wall(true, sy, sx, w);
    m.hole(OPEN_FRONT, true, h, mid, 24.0, 1, -1);
    // (the sacristy: a door out at the back, and one into the choir)
    m.hole(OPEN_BACK, true, 0.0, 300.0, 22.0, 2, -1);
    m.hole(OPEN_INNER, false, sx, 70.0, 22.0, 0, 2);
    // high windows in the front, lighting the loft, to both sides of the tower
    for u in [52.0, s.w - 52.0] {
        m.hole(OPEN_WINDOW, true, h, u, 16.0, 0, -1);
    }
    m.hole(OPEN_WINDOW, true, 0.0, 60.0, 16.0, 0, -1);
    let cy = choir(s);
    for y in [70.0, cy + 50.0] {
        m.hole(OPEN_WINDOW, false, 0.0, y, 18.0, 0, -1);
        let sacristy = y < SACRISTY_Y; // (there it keeps clear of the wardrobe)
        m.hole(OPEN_WINDOW, false, w, if sacristy { 42.0 } else { y }, 18.0, if sacristy { 2 } else { 0 }, -1);
    }
    // small ones under the loft
    m.hole(OPEN_WINDOW, false, 0.0, s.d - 80.0, 16.0, 0, -1);
    m.hole(OPEN_WINDOW, false, w, s.d - 80.0, 16.0, 0, -1);
    HousePlan { cw: cw, ch: ch, floors: vec![m.f] }
}

// How high a window is over the ground floor, from its sill to its head: by the wall it is in (0 back, 1 front, 2 and 3 the sides)
// and its place along y.
pub fn window(s: &HouseSpec, side: i32, y: f64) -> (f64, f64) {
    if side == 1 {
        (124.0, 182.0)
    } else if side == 0 {
        (60.0, 156.0)
    } else if side == 3 && y < SACRISTY_Y {
        (26.0, 64.0)
    } else if y < loft_edge(s) - 16.0 {
        (44.0, 168.0)
    } else {
        (36.0, 82.0)
    }
}

pub const DOOR_UP: f64 = 84.0; // the front door's height

// The open house's cuts: the church's own window heights, and a taller front door.
pub fn reshape(h: &mut HouseWalk) {
    if !is(h.spec.civic) {
        return;
    }
    let s = h.spec;
    let floor = s.base + GROUND_UP;
    let f0 = s.front_b - s.d;
    for n in 0..h.cuts.len() {
        let c = h.cuts[n];
        if c.door {
            if c.front {
                h.cuts[n].z1 = floor + DOOR_UP;
            }
        } else {
            let y = if c.side >= 2 { (c.lo + c.hi) * 0.5 - f0 } else { 0.0 };
            let (z0, z1) = window(&s, c.side as i32, y);
            h.cuts[n].z0 = floor + z0;
            h.cuts[n].z1 = floor + z1;
        }
    }
}

// Its steeple by itself, for the view from afar (worldvk's landmarks.rs): the geometry the chunks draw above the eaves, from the
// corner of chunk (cx, cy), weathered as the chunk's house is.
pub fn far_steeple(s: &HouseSpec, pal: &Pal, cx: i32, cy: i32) -> FarPiece {
    let own = upkeep::own(pal, s.lcx, s.lcy);
    let pal = own.as_ref().unwrap_or(pal);
    let mut b = Batch::new();
    let fr = Frame { x: s.lcx - (cx as f64) * 1000.0, y: s.lcy - (cy as f64) * 1000.0, fx: s.fx, fy: s.fy };
    church_looks::steeple(&mut b, &fr, pal, s);
    upkeep::mark(&mut b, 0, pal);
    FarPiece { cx: cx, cy: cy, batch: b }
}

pub fn furnish(plan: &HousePlan, s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    let kind = plan.floors[floor].rooms[room].kind;
    if kind == NAVE {
        // the credence: a small dark cupboard for what a service needs, against the wall of the choir
        piece(seed, floor, room, COUNTER, OUTER_T + 8.0, 126.0, [32.0, 16.0, 27.0], 1, out);
    } else if kind == SACRISTY {
        piece(seed, floor, room, WARDROBE, s.w - OUTER_T - 11.0, 92.0, [38.0, 20.0, 62.0], 3, out);
        piece(seed, floor, room, DRESSER, SACRISTY_X + 3.0 + 12.0, 30.0, [32.0, 22.0, 30.0], 1, out);
    }
}

// What stands in the church besides its furniture (church_looks.rs draws each).
pub const PEW: u8 = 0;
pub const PEW_DOWN: u8 = 1; // one tipped over
pub const ALTAR: u8 = 2;
pub const RETABLE: u8 = 3;
pub const STATUE: u8 = 4;
pub const PULPIT: u8 = 5;
pub const FONT: u8 = 6;
pub const CONFESSIONAL: u8 = 7;
pub const SIDE_ALTAR: u8 = 8;
pub const HARMONIUM: u8 = 9;
pub const STOOL: u8 = 10;
pub const PROP: u8 = 11; // a post under the loft's edge

#[derive(Clone, Copy)]
pub struct Fitting {
    pub kind: u8,
    pub b: Block,
}

// Everything of the list above, in the house's frame. The same for the open house (walked into) and its picture.
pub fn fittings(s: &HouseSpec) -> Vec<Fitting> {
    let floor = s.base + GROUND_UP;
    let step = floor + 8.0;
    let loft = floor + LOFT_UP;
    let mut out: Vec<Fitting> = Vec::new();
    let add = |out: &mut Vec<Fitting>, kind: u8, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64| {
        out.push(Fitting { kind: kind, b: block(s, x0, x1, y0, y1, z0, z1) });
    };
    let cy = choir(s);
    add(&mut out, ALTAR, 134.0, 218.0, 26.0, 54.0, step, step + 34.0);
    add(&mut out, RETABLE, 138.0, 214.0, OUTER_T, OUTER_T + 8.0, step, floor + 156.0);
    add(&mut out, STATUE, 108.0, 130.0, OUTER_T, OUTER_T + 20.0, step, step + 84.0);
    add(&mut out, STATUE, 222.0, 244.0, OUTER_T, OUTER_T + 20.0, step, step + 84.0);
    add(&mut out, SIDE_ALTAR, OUTER_T, OUTER_T + 22.0, 44.0, 90.0, step, step + 30.0);
    add(&mut out, PULPIT, OUTER_T, 48.0, cy - 4.0, cy + 32.0, floor, floor + 70.0);
    add(&mut out, FONT, 264.0, 286.0, cy - 30.0, cy - 8.0, step, step + 30.0);
    add(&mut out, CONFESSIONAL, s.w - OUTER_T - 26.0, s.w - OUTER_T, cy + 76.0, cy + 132.0, floor, floor + 82.0);
    // two blocks of pews, an aisle a body and a half wide between them; some pushed aside, and one tipped over
    let porch = s.d - TOWER_DEEP - 14.0;
    let ladder = loft_edge(s) - 56.0;
    let mut y = cy + 40.0;
    let mut row = 0;
    while y + 14.0 < s.d - 40.0 {
        for side in 0..2 {
            let (mut x0, mut x1) = if side == 0 { (40.0, 154.0) } else { (198.0, 312.0) };
            let mut at = y;
            if side == 0 && y + 14.0 > ladder && y < loft_edge(s) {
                x0 = 80.0; // the way to the ladder
            }
            if y + 14.0 > porch {
                if side == 0 { x1 = TOWER_X0 - 14.0; } else { x0 = TOWER_X1 + 14.0; }
            }
            let shoved = (row * 3 + side * 5) % 7;
            if shoved == 3 && y + 14.0 <= porch {
                x0 += 10.0;
                x1 += 10.0;
                at += 5.0;
            }
            if row == 2 && side == 1 && y + 14.0 <= porch {
                add(&mut out, PEW_DOWN, x0 + 4.0, x1 - 6.0, at - 2.0, at + 16.0, floor, floor + 16.0);
            } else {
                add(&mut out, PEW, x0, x1, at, at + 14.0, floor, floor + 30.0);
            }
        }
        y += 36.0;
        row += 1;
    }
    for x0 in [TOWER_X0 + 2.0, TOWER_X1 - 10.0] {
        add(&mut out, PROP, x0, x0 + 8.0, loft_edge(s) + 1.0, loft_edge(s) + 9.0, floor, loft - LOFT_T);
    }
    // the harmonium on the loft beside the tower, and the stool before it
    add(&mut out, HARMONIUM, 270.0, 326.0, s.d - 40.0, s.d - OUTER_T, loft, loft + 40.0);
    add(&mut out, STOOL, 288.0, 308.0, s.d - 62.0, s.d - 46.0, loft, loft + 18.0);
    out
}

// The tower's walls from the ground floor up, with their doorways and the belfry's arches, in the house's frame. The front wall only
// from where the nave's ends; under that it is the nave's own. Walked into, drawn and met outside from this one list.
pub fn tower_walls(s: &HouseSpec) -> Vec<Block> {
    let floor = s.base + GROUND_UP;
    let loft = floor + LOFT_UP;
    let eaves = s.base + GROUND_UP + WALL_HIGH;
    let (sill, head, top) = (s.base + BELFRY_UP + SILL, s.base + BELFRY_UP + OPEN_UP, s.base + TOWER_HIGH);
    let (back, front) = (s.d - TOWER_DEEP, s.d);
    let mid = (TOWER_X0 + TOWER_X1) * 0.5;
    let my = (back + front) * 0.5;
    let mut out: Vec<Block> = Vec::new();
    let add = |out: &mut Vec<Block>, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64| {
        out.push(block(s, x0, x1, y0, y1, z0, z1));
    };
    // the sides
    for x0 in [TOWER_X0, TOWER_X1 - TOWER_T] {
        let x1 = x0 + TOWER_T;
        add(&mut out, x0, x1, back + TOWER_T, front - TOWER_T, floor, sill);
        add(&mut out, x0, x1, back + TOWER_T, my - OPEN_HALF, sill, head);
        add(&mut out, x0, x1, my + OPEN_HALF, front - TOWER_T, sill, head);
        add(&mut out, x0, x1, back + TOWER_T, front - TOWER_T, head, top);
    }
    // the back: a doorway from the porch into the nave, one from the loft above it
    let (l, r) = (mid - ARCH_HALF, mid + ARCH_HALF);
    add(&mut out, TOWER_X0, l, back, back + TOWER_T, floor, sill);
    add(&mut out, r, TOWER_X1, back, back + TOWER_T, floor, sill);
    add(&mut out, l, r, back, back + TOWER_T, floor + ARCH_UP, loft);
    add(&mut out, l, r, back, back + TOWER_T, loft + LOFT_ARCH_UP, sill);
    add(&mut out, TOWER_X0, mid - OPEN_HALF, back, back + TOWER_T, sill, head);
    add(&mut out, mid + OPEN_HALF, TOWER_X1, back, back + TOWER_T, sill, head);
    add(&mut out, TOWER_X0, TOWER_X1, back, back + TOWER_T, head, top);
    // the front, above the nave's
    add(&mut out, TOWER_X0, TOWER_X1, front - TOWER_T, front, eaves, sill);
    add(&mut out, TOWER_X0, mid - OPEN_HALF, front - TOWER_T, front, sill, head);
    add(&mut out, mid + OPEN_HALF, TOWER_X1, front - TOWER_T, front, sill, head);
    add(&mut out, TOWER_X0, TOWER_X1, front - TOWER_T, front, head, top);
    out
}

// The space inside the tower, which the nave's ceiling is cut open for, in the house's frame (its heights are not used).
pub fn shaft(s: &HouseSpec) -> Block {
    block(s, TOWER_X0 + TOWER_T, TOWER_X1 - TOWER_T, s.d - TOWER_DEEP + TOWER_T, s.d - TOWER_T, 0.0, 0.0)
}

// Is the point (a, f) of the house's frame inside the tower of this house, where no ceiling is?
pub fn open_above(s: &HouseSpec, a: f64, f: f64) -> bool {
    is(s.civic) && shaft(s).has(a, f)
}

// Is (x, y, z) of the world in the tower, under its helmet?
pub fn in_tower(s: &HouseSpec, x: f64, y: f64, z: f64) -> bool {
    if !is(s.civic) {
        return false;
    }
    let (a, f) = to_local(s, x, y);
    z > s.base && z < s.base + TOWER_HIGH && shaft(s).has(a, f)
}

// The two ladders: from the nave's floor up to the loft's edge, and from the loft inside the tower up to the belfry's.
pub fn mounts(s: &HouseSpec) -> [Mount; 2] {
    let floor = s.base + GROUND_UP;
    let loft = floor + LOFT_UP;
    let (a0, f0) = (s.shift - s.w * 0.5, s.front_b - s.d);
    let up = |x: f64, edge: f64, foot: f64, deck: f64| crate::ladders::against(a0 + x, f0 + edge, foot, deck);
    [up(48.0, loft_edge(s), floor, loft), up((TOWER_X0 + TOWER_X1) * 0.5, s.d - DECK_DEEP, loft, s.base + BELFRY_UP)]
}

// What stands in the open house and stops people, the floors one stands on above the ground, and what the camera stays under.
pub fn fit(h: &mut HouseWalk) {
    if !is(h.spec.civic) {
        return;
    }
    let s = h.spec;
    let floor = s.base + GROUND_UP;
    let loft = floor + LOFT_UP;
    let bz = s.base + BELFRY_UP;
    let cy = choir(&s);
    // the choir's step
    h.floors.push(block(&s, OUTER_T, SACRISTY_X - 3.0, OUTER_T, SACRISTY_Y + 3.0, floor, floor + 8.0));
    h.floors.push(block(&s, OUTER_T, s.w - OUTER_T, SACRISTY_Y + 3.0, cy, floor, floor + 8.0));
    for f in fittings(&s) {
        h.pieces.push(f.b);
    }
    for w in tower_walls(&s) {
        h.solid.push(w);
        h.partitions.push(w);
    }
    // the loft with its balustrade, and the belfry's floor with the rail at the ladder's side
    let gallery = block(&s, OUTER_T, s.w - OUTER_T, loft_edge(&s), s.d - OUTER_T, loft - LOFT_T, loft);
    h.decks.push(gallery);
    h.edges.push(block(&s, 0.0, s.w, loft_edge(&s) - 20.0, loft_edge(&s) + 5.0, loft, loft + HOLDS));
    let shaft = |y0: f64, z0: f64, z1: f64| block(&s, TOWER_X0 + TOWER_T, TOWER_X1 - TOWER_T, y0, s.d - TOWER_T, z0, z1);
    let top = shaft(s.d - DECK_DEEP, bz - LOFT_T, bz);
    h.decks.push(top);
    let mut rail = shaft(s.d - DECK_DEEP - 20.0, bz, bz + HOLDS);
    rail.f1 = top.f0 + 5.0;
    h.edges.push(rail);
    h.cover.push(gallery);
    h.cover.push(top);
    h.cover.push(shaft(s.d - TOWER_DEEP + TOWER_T, s.base + TOWER_HIGH, s.base + TOWER_HIGH + 4.0));
}

// What stops the camera, aircraft and shots over the nave's roof: the tower's walls with their arches, and the helmet. (Whoever
// stands in the belfry is within the walls, and is not put out.)
pub fn collision(s: &HouseSpec, obs: &mut Vec<Obstacle>) {
    if !is(s.civic) {
        return;
    }
    let eaves = s.base + GROUND_UP + WALL_HIGH;
    let mut add = |a: f64, f: f64, half: (f64, f64), z0: f64, top: f64| {
        let mut o = Obstacle::new(KIND_BOX);
        let (x, y) = to_world(s, a, f);
        o.x = x;
        o.y = y;
        o.ux = -s.fy;
        o.uy = s.fx;
        o.hu = half.0;
        o.hv = half.1;
        o.z0 = z0;
        o.top = top;
        o.rooftop = true;
        (o.lot_x, o.lot_y) = (s.lcx, s.lcy);
        obs.push(o);
    };
    for w in tower_walls(s) {
        if w.z1 > eaves {
            add((w.a0 + w.a1) * 0.5, (w.f0 + w.f1) * 0.5, ((w.a1 - w.a0) * 0.5, (w.f1 - w.f0) * 0.5), w.z0.max(eaves), w.z1);
        }
    }
    let f = s.front_b - TOWER_DEEP * 0.5;
    add(s.shift, f, (76.0, 76.0), s.base + TOWER_HIGH, s.base + 600.0);
    add(s.shift, f, (30.0, 30.0), s.base + 600.0, s.base + HELMET_TOP);
}

pub fn room_colour(pal: &Pal, room: u8) -> Option<Color> {
    if room == NAVE || room == PORCH {
        Some(pal.hex(0xcfc9b4))
    } else if room == SACRISTY {
        Some(pal.hex(0xc4bda6))
    } else {
        None
    }
}

// Poor as a house's: what a parish kept, and what whoever slept here left.
pub fn supplies(room: u8) -> Option<(u32, u32, &'static [ItemId])> {
    if room == NAVE {
        Some((1, 2, &[item::CLOTH, item::DIRTY_CLOTHES, item::BEANS, item::EMPTY_BOTTLE, item::BATTERIES]))
    } else if room == SACRISTY {
        Some((1, 2, &[item::CLOTH, item::BANDAGE, item::BANDAGE, item::BREAD, item::WATER, item::BATTERIES]))
    } else {
        None
    }
}
