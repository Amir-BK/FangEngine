// sites - the buildings one can walk into that are not houses (docs/design/houses.md, "Tower, hangar and sheds"): an airfield's control
// tower and hangar, and the garden sheds. Each is a HouseWalk like an open house, so walkers, zombies, doors, sight and the camera ask it
// the same questions; what differs is here: the tower's cab is wider than its shaft, the hangar has one tall room behind two sliding
// leaves, a shed has thin walls and its floor on the ground. Their HouseSpec's `civic` is one of the codes below. The tower and the hangar
// are lots of their chunk with a plan each; a shed needs none. An airfield's compound (airbase.rs) has two more, each one room with a
// plan: the guards' hut at its gate and an arched store.

use fang::batch::{Batch, GRAIN_NONE, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_GLASS, MAT_INDOOR, MAT_LIT, MAT_PLASTER, MAT_SIDING, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin};
use worldgen::airbase::Place;
use worldgen::furnish::{Piece, BED, BOOKSHELF, CHAIR, COUNTER, DESK, FRIDGE, OF_SEED, SOFA, STOVE, TABLE, WARDROBE};
use worldgen::hash::mix;
use worldgen::houseplan::{Floor, HousePlan, Opening, Room, OPEN_FRONT, OPEN_WINDOW};
use worldgen::outposts::WATCH;
use worldgen::terrain::{Ctx, HOME_STOREY, STOREY};

use crate::walls::Walls;
use crate::airfield::{tower_paint, HANGAR_RISE, HANGAR_WALL, TOWER, TOWER_CAB, TOWER_TOP};
use crate::civic::SERVICE;
use crate::doors::{Doors, FRONT_HALF};
use crate::gfx::Pal;
use crate::housewalk::{find_plan, fits, Block, Cut, DoorStep, HouseWalk, PlanSlot, WallRun, GROUND_UP, OUTER_T};
use crate::interior::{self, face, FACE_A, FACE_F, FACE_H};
use crate::nightlights;
use crate::oldbase;
use crate::roompaint;
use crate::obstacle::Obstacle;
use crate::shapes::{quad_pts, tri_pts};
use crate::stairlooks;
use crate::town::{Frame, HouseSpec};

pub const CONTROL: u8 = 11; // the control tower; the codes below it are worldgen's (civic.rs, outposts.rs)
pub const HANGAR: u8 = 12;
pub const SHED: u8 = 13;
pub const GATEHOUSE: u8 = 17; // (14 to 16 are worldgen's)
pub const STORE: u8 = 18;

// Is it one of the codes drawn here (or a public space between them, which is no building)? The codes of town lots are not.
pub fn of_sites(civic: u8) -> bool {
    civic >= CONTROL && civic < worldgen::civic::LOT_KINDS
}

const ROOF_UP: f64 = GROUND_UP; // the floors stand this much above the base, so the walls go up by as much: the top storey is as high as the others
pub(crate) const SOLE: f64 = 10.0; // the tower and the hangar are drawn from this far below their pad
pub(crate) const CAB_OVER: f64 = 48.0; // the cab stands out this far round the shaft
pub(crate) const CAB_SILL: f64 = 38.0; // its windows begin this high above its floor
pub const HANGAR_UP: f64 = 6.0; // the hangar's floor above the pad: over the apron, which is 4 above it
pub const GATE_HALF: f64 = 165.0; // half the hangar's way in, with the leaves slid as far as the wall goes
const LEAF_W: f64 = 385.0; // each of its two leaves
const GATE_TOP: f64 = 150.0; // above the pad
const SHED_T: f64 = 4.0; // a shed's walls
pub(crate) const SHED_UP: f64 = 2.0; // its floor above the ground
const SHED_WALL: f64 = 68.0;
const SHED_RIDGE: f64 = 94.0;
pub(crate) const SHED_DOOR: [f64; 2] = [2.0, 42.0]; // across its front
pub const SHED_MID: f64 = 22.0; // its middle
pub(crate) const SHED_WINDOW: [f64; 2] = [-32.0, -10.0];
pub(crate) const SHED_DOOR_H: f64 = 60.0;
const SHED_SLOPE: f64 = 5.0; // ground that rises more than this under it leaves no room to stand: it stays closed

// How a chunk is built, as far as these buildings ask.
pub struct Ask<'a> {
    pub houses: bool,
    pub inner: bool,
    pub plans: &'a Vec<PlanSlot>,
    pub doors: &'a Doors,
}

impl Ask<'_> {
    // Does the door of one that is drawn closed stand open?
    pub(crate) fn ajar(&self, s: &HouseSpec) -> bool {
        !self.doors.worked || self.doors.front_open(s)
    }
}

pub fn control_spec(x: f64, y: f64, fx: f64, fy: f64, half: f64, alt: f64) -> HouseSpec {
    HouseSpec { civic: CONTROL, lcx: x, lcy: y, fx: fx, fy: fy, w: half * 2.0, d: half * 2.0, front_b: half, shift: 0.0, storeys: 10, wi: 0, ri: 0, pitched: false, ridge_lat: false, base: alt, door_side: 0 }
}

pub fn hangar_spec(x: f64, y: f64, fx: f64, fy: f64, hu: f64, hv: f64, alt: f64) -> HouseSpec {
    HouseSpec { civic: HANGAR, lcx: x, lcy: y, fx: fx, fy: fy, w: hu * 2.0, d: hv * 2.0, front_b: hv, shift: 0.0, storeys: 1, wi: 1, ri: 1, pitched: true, ridge_lat: true, base: alt + HANGAR_UP - GROUND_UP, door_side: 0 }
}

// A box obstacle becomes the box of this building: who asks can tell whether it is open (World::opened).
pub fn name(o: &mut Obstacle, s: &HouseSpec) {
    o.house = true;
    o.civic = s.civic;
    o.lot_x = s.lcx;
    o.lot_y = s.lcy;
    o.own_cx = (s.lcx / 1000.0).floor() as i32;
    o.own_cy = (s.lcy / 1000.0).floor() as i32;
}

// From one floor of a building to the next. Every height of a storey, near, far and in the rules, comes from here.
pub fn storey(civic: u8) -> f64 {
    if civic == CONTROL || civic == HANGAR || civic == SHED || civic == worldgen::outposts::WATCH {
        STOREY
    } else if civic == worldgen::civic::BARN {
        200.0
    } else if civic == worldgen::civic::SHOP {
        130.0
    } else if civic == worldgen::civic::DINER || civic == worldgen::civic::FUEL {
        120.0
    } else {
        crate::wharf::storey(civic).unwrap_or(HOME_STOREY)
    }
}

// How many storeys a building has whose walls are this high above its base (`height` the other way round).
pub fn storeys_in(civic: u8, high: f64) -> i32 {
    ((high - ROOF_UP) / storey(civic)).round() as i32
}

// The same height for so many storeys (the control tower, the hangar and the sheds have their own: `height`).
pub fn height_of(civic: u8, storeys: i32) -> f64 {
    (storeys as f64) * storey(civic) + ROOF_UP
}

// From the base to the top of the walls.
pub fn height(s: &HouseSpec) -> f64 {
    if s.civic == CONTROL {
        TOWER_TOP - SOLE
    } else if s.civic == HANGAR {
        HANGAR_WALL + GROUND_UP - HANGAR_UP
    } else {
        height_of(s.civic, s.storeys)
    }
}

// How far the top storey stands out over the ones below.
pub fn over(s: &HouseSpec) -> f64 {
    if s.civic == CONTROL {
        CAB_OVER
    } else {
        0.0
    }
}

pub fn hut_spec(civic: u8, p: &Place, alt: f64) -> HouseSpec {
    HouseSpec { civic: civic, lcx: p.x, lcy: p.y, fx: p.fx, fy: p.fy, w: p.w, d: p.d, front_b: p.d * 0.5, shift: 0.0, storeys: 1, wi: 1, ri: 1, pitched: false, ridge_lat: false, base: alt, door_side: 0 }
}

pub fn is_hut(civic: u8) -> bool {
    civic == GATEHOUSE || civic == STORE
}

// A hut is one room: its door in the front, windows in the side walls, and a gatehouse's in the back wall too.
fn hut_plan(s: &HouseSpec) -> HousePlan {
    let (cw, ch) = if s.civic == STORE { (24, 32) } else { (16, 16) };
    let (w, h) = (cw as f64, ch as f64);
    let half = 21.0 * w / s.w; // a house's door
    let mut openings = vec![Opening { kind: OPEN_FRONT, along_i: true, at: h, from: w * 0.5 - half, to: w * 0.5 + half, a: 0, b: -1 }];
    let window = 30.0 * h / s.d;
    for side in [0.0, 1.0] {
        if s.civic == STORE {
            for at in [0.28, 0.72] {
                openings.push(Opening { kind: OPEN_WINDOW, along_i: false, at: side * w, from: h * at - window, to: h * at + window, a: 0, b: -1 });
            }
        } else {
            openings.push(Opening { kind: OPEN_WINDOW, along_i: false, at: side * w, from: h * 0.5 - window, to: h * 0.5 + window, a: 0, b: -1 });
        }
    }
    if s.civic == GATEHOUSE {
        openings.push(Opening { kind: OPEN_WINDOW, along_i: true, at: 0.0, from: w * 0.5 - 30.0 * w / s.w, to: w * 0.5 + 30.0 * w / s.w, a: 0, b: -1 });
    }
    let room = Room { kind: SERVICE + s.civic, rects: vec![[0.0, 0.0, w, h]] };
    HousePlan { cw: cw, ch: ch, floors: vec![Floor { rooms: vec![room], walls: Vec::new(), openings: openings, stairs: Vec::new() }] }
}

// The tower has the fire lookout's storeys, without its windows and with wider stairs; the hangar is one room.
pub fn plan(s: &HouseSpec) -> HousePlan {
    if is_hut(s.civic) {
        return hut_plan(s);
    }
    if s.civic == CONTROL {
        let mut like = *s;
        like.civic = WATCH;
        let mut p = crate::civic::plan(&like);
        for k in 0..p.floors.len() {
            let mut doors: Vec<Opening> = Vec::new();
            for n in 0..p.floors[k].openings.len() {
                if p.floors[k].openings[n].kind != OPEN_WINDOW {
                    doors.push(p.floors[k].openings[n]);
                }
            }
            p.floors[k].openings = doors;
            // up one wall of the shaft, across the back and up the other, round an open well; the last to the cab is narrower, for its floor
            if let Some(q) = p.floors[k].stairs.first_mut() {
                let last = k + 2 == s.storeys as usize;
                q.rect = [0.0, 0.0, if last { 112.0 * (p.cw as f64) / s.w } else { p.cw as f64 }, 8.6];
            }
        }
        let top = p.floors.len() - 1;
        p.floors[top].rooms[0].kind = SERVICE + CONTROL;
        return p;
    }
    let half = GATE_HALF * 24.0 / s.w;
    let gate = Opening { kind: OPEN_FRONT, along_i: true, at: 16.0, from: 12.0 - half, to: 12.0 + half, a: 0, b: -1 };
    let room = Room { kind: SERVICE + s.civic, rects: vec![[0.0, 0.0, 24.0, 16.0]] };
    HousePlan { cw: 24, ch: 16, floors: vec![Floor { rooms: vec![room], walls: Vec::new(), openings: vec![gate], stairs: Vec::new() }] }
}

// The controllers' desks under the cab's front windows; a workbench and shelves along the hangar's back wall.
pub fn furnish(s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    let add = |out: &mut Vec<Piece>, kind, x, y, hx, hy, h, turn| {
        out.push(Piece { kind: kind, floor: floor, room: room, x: x, y: y, hx: hx, hy: hy, base: 0.0, height: h, turn: turn, blocks: true, house: seed, tint: mix(seed, out.len() as u32), state: OF_SEED });
    };
    if s.civic == CONTROL && floor + 1 == s.storeys as usize {
        let y = s.d + CAB_OVER - OUTER_T - 16.0;
        add(out, DESK, s.w * 0.5, y, 40.0, 13.0, 26.0, 2);
        add(out, CHAIR, s.w * 0.5, y - 26.0, 10.0, 10.0, 33.0, 2);
        add(out, COUNTER, s.w * 0.5 - 110.0, y, 34.0, 13.0, 27.0, 2);
    } else if s.civic == HANGAR {
        // a workshop round the walls: the middle (x 200..900 beyond y 150) and the front stay free for the aircraft. Back wall: benches,
        // shelves of parts, a group of lockers. Each side: a bench, shelves, a table, lockers. Back left corner: the mechanics' break.
        let w = s.w;
        for x in [230.0, 370.0, 510.0, 650.0] {
            add(out, COUNTER, x, 28.0, 60.0, 13.0, 27.0, 0);
        }
        add(out, BOOKSHELF, 800.0, 21.0, 23.0, 6.0, 60.0, 0);
        add(out, BOOKSHELF, 860.0, 21.0, 23.0, 6.0, 60.0, 0);
        for x in [w - 170.0, w - 124.0, w - 78.0] {
            add(out, WARDROBE, x, 26.0, 23.0, 11.0, 62.0, 0);
        }
        // the break corner: a fridge on the back wall, a sofa and a table with four chairs
        add(out, FRIDGE, 28.0, 26.0, 11.0, 10.5, 58.0, 0);
        add(out, SOFA, 30.0, 100.0, 15.0, 34.0, 28.0, 1);
        add(out, TABLE, 104.0, 90.0, 17.0, 31.0, 25.0, 1);
        add(out, CHAIR, 132.0, 75.0, 7.5, 7.5, 30.0, 3);
        add(out, CHAIR, 132.0, 105.0, 7.5, 7.5, 30.0, 3);
        add(out, CHAIR, 104.0, 48.0, 7.5, 7.5, 30.0, 0);
        add(out, CHAIR, 104.0, 132.0, 7.5, 7.5, 30.0, 2);
        // the left side
        add(out, COUNTER, 28.0, 260.0, 13.0, 60.0, 27.0, 1);
        add(out, BOOKSHELF, 21.0, 380.0, 6.0, 23.0, 60.0, 1);
        add(out, TABLE, 32.0, 440.0, 17.0, 31.0, 25.0, 1);
        add(out, WARDROBE, 26.0, 540.0, 11.0, 23.0, 62.0, 1);
        add(out, WARDROBE, 26.0, 590.0, 11.0, 23.0, 62.0, 1);
        // the right side
        add(out, COUNTER, w - 28.0, 260.0, 13.0, 60.0, 27.0, 3);
        add(out, COUNTER, w - 28.0, 110.0, 13.0, 50.0, 27.0, 3);
        add(out, BOOKSHELF, w - 21.0, 380.0, 6.0, 23.0, 60.0, 3);
        add(out, TABLE, w - 32.0, 440.0, 17.0, 31.0, 25.0, 3);
        add(out, WARDROBE, w - 26.0, 540.0, 11.0, 23.0, 62.0, 3);
        add(out, WARDROBE, w - 26.0, 590.0, 11.0, 23.0, 62.0, 3);
    } else if s.civic == GATEHOUSE {
        // the guard's desk under the window towards the road's far end; behind the guard a narrow bed for the one off duty, a locker in
        // the front corner, and a stove
        add(out, DESK, 28.0, s.d * 0.5, 13.0, 40.0, 26.0, 1);
        add(out, CHAIR, 60.0, s.d * 0.5, 10.0, 10.0, 33.0, 3);
        add(out, BED, s.w - 34.0, 48.0, 17.0, 32.0, 22.0, 0);
        add(out, WARDROBE, s.w - 26.0, s.d - 40.0, 11.0, 23.0, 62.0, 3);
        add(out, STOVE, 28.0, s.d - 26.0, 11.0, 10.0, 30.0, 2);
    } else if s.civic == STORE {
        // the walls between the windows (at 0.28 and 0.72 of the depth) carry shelves, packing benches stand under the windows, and
        // double rows of racks (two shelves back to back) are in the middle, with aisles between them and a way from the door to the back
        for y in [s.d * 0.1, s.d * 0.47, s.d * 0.87] {
            add(out, BOOKSHELF, 22.0, y, 7.0, 40.0, 58.0, 1);
            add(out, BOOKSHELF, s.w - 22.0, y, 7.0, 40.0, 58.0, 3);
        }
        for at in [0.28, 0.72] {
            add(out, COUNTER, 28.0, s.d * at, 13.0, 34.0, 27.0, 1);
            add(out, COUNTER, s.w - 28.0, s.d * at, 13.0, 34.0, 27.0, 3);
        }
        for x in [s.w * 0.28, s.w * 0.5, s.w * 0.72] {
            for k in 0..5 {
                let y = s.d * 0.29 + (k as f64) * 46.0;
                add(out, BOOKSHELF, x - 6.0, y, 6.0, 23.0, 60.0, 3);
                add(out, BOOKSHELF, x + 6.0, y, 6.0, 23.0, 60.0, 1);
            }
        }
        // the storeman's desk beside the way in, whose chair looks into the store over it, and the packing bench at the back
        add(out, DESK, 130.0, s.d - 74.0, 34.0, 13.0, 26.0, 0);
        add(out, CHAIR, 130.0, s.d - 48.0, 7.5, 7.5, 30.0, 2);
        add(out, COUNTER, s.w * 0.5, 28.0, 60.0, 13.0, 27.0, 0);
        add(out, WARDROBE, s.w * 0.5 - 110.0, 26.0, 23.0, 11.0, 62.0, 0);
    }
}

// Where window `m` of the three in a wall of the cab is, which goes from lo to hi.
pub(crate) fn cab_window(lo: f64, hi: f64, m: usize) -> (f64, f64) {
    let u0 = lo + (hi - lo) * (m as f64) / 3.0 + if m == 0 { OUTER_T + 4.0 } else { 6.0 };
    let u1 = lo + (hi - lo) * ((m + 1) as f64) / 3.0 - if m == 2 { OUTER_T + 4.0 } else { 6.0 };
    (u0, u1)
}

// What the planner's walls and holes do not say: the cab's wider walls and its windows, and the size of the hangar's way in.
pub fn reshape(h: &mut HouseWalk) {
    if h.spec.civic == CONTROL {
        let top = h.storeys - 1;
        let mut walls: Vec<WallRun> = Vec::new();
        for n in 0..h.walls.len() {
            if h.walls[n].floor != top {
                walls.push(h.walls[n]);
            }
        }
        h.walls = walls;
        let (a0, a1, f0, f1) = h.foot(top);
        h.ring(top, a0, a1, f0, f1, OUTER_T);
        let z0 = h.floor_z(top) + CAB_SILL;
        let z1 = h.top() - 10.0;
        for side in 0..4 {
            let along_i = side < 2;
            let (lo, hi) = if along_i { (a0, a1) } else { (f0, f1) };
            let t = if side == 0 { f0 } else if side == 1 { f1 - OUTER_T } else if side == 2 { a0 } else { a1 - OUTER_T };
            for m in 0..3 {
                let (u0, u1) = cab_window(lo, hi, m);
                h.cuts.push(Cut { floor: top, door: false, front: false, along_i: along_i, lo: u0, hi: u1, t0: t, t1: t + OUTER_T, z0: z0, z1: z1, side: side });
            }
        }
    } else if h.spec.civic == HANGAR {
        for n in 0..h.cuts.len() {
            h.cuts[n].lo = -GATE_HALF;
            h.cuts[n].hi = GATE_HALF;
            h.cuts[n].z1 = h.spec.base + GROUND_UP - HANGAR_UP + GATE_TOP;
        }
    }
}

// The tower's or the hangar's walls and rooms, if the chunk is to have them and the plan is there.
fn open_up<'a>(ctx: &Ctx, pal: &Pal, s: &HouseSpec, ask: &Ask<'a>) -> Option<(HouseWalk, &'a PlanSlot)> {
    if !ask.inner {
        return None;
    }
    let plans: &'a Vec<PlanSlot> = ask.plans;
    let i = find_plan(plans, s)?;
    if !fits(s, &plans[i].plan) {
        return None;
    }
    let pad = s.base + if s.civic == HANGAR { GROUND_UP - HANGAR_UP } else { 0.0 };
    let mut h = HouseWalk::new(ctx, s, &plans[i].plan, pad - SOLE, pal.rich, ask.doors);
    h.add_pieces(&plans[i].pieces);
    if s.civic == CONTROL && pal.rich {
        for n in 0..h.doors.len() {
            h.doors[n].lit[0] = true; // the front door: its low side is the inside
        }
    }
    Some((h, &plans[i]))
}

fn frame_of(s: &HouseSpec, ox: f64, oy: f64) -> Frame {
    Frame { x: s.lcx - ox, y: s.lcy - oy, fx: s.fx, fy: s.fy }
}

pub(crate) struct Skin {
    pub mat: u8,
    pub col: Color,
    pub grain: u8, // of a wall: how high it stands (roompaint.rs), or GRAIN_NONE
}

// The four walls of storey k, `t` thick, with their holes: outside from z0 to z1, inside from the floor to `in_long` (the walls along
// `a`) or `in_end` (the two others), and the jambs, sills and lintels of the holes (`sides`). No hole goes higher than `head`.
pub(crate) fn shell(b: &mut Batch, fr: &Frame, h: &HouseWalk, k: usize, t: f64, z: [f64; 2], in_long: f64, in_end: f64, head: f64, outside: &Skin, inside: &Skin, sides: &Skin) {
    let was = b.grain;
    let (a0, a1, f0, f1) = h.foot(k);
    let floor = h.floor_z(k);
    for side in 0..4 {
        let axis = if side < 2 { FACE_F } else { FACE_A };
        let dir = if side == 1 || side == 3 { 1.0 } else { -1.0 };
        let line = if side == 0 { f0 } else if side == 1 { f1 } else if side == 2 { a0 } else { a1 };
        let (lo, hi) = if side < 2 { (a0, a1) } else { (f0, f1) };
        let top = if side < 2 { in_long } else { in_end };
        for turn in 0..2 {
            // outside, then inside
            let (skin, p, way, u0, u1, z0, z1) = if turn == 0 { (outside, line, dir, lo, hi, z[0], z[1]) } else { (inside, line - dir * t, -dir, lo + t, hi - t, floor, top) };
            b.mat = skin.mat;
            b.grain = skin.grain;
            let mut u = u0;
            loop {
                // the next hole along the wall
                let mut next: Option<Cut> = None;
                for n in 0..h.cuts.len() {
                    let c = h.cuts[n];
                    if c.floor == k && c.side == side && c.lo >= u - 0.01 && (next.is_none() || c.lo < next.unwrap().lo) {
                        next = Some(c);
                    }
                }
                let c = match next {
                    Some(c) => c,
                    None => break,
                };
                face(b, fr, axis, p, u, c.lo, z0, z1, way, skin.col);
                face(b, fr, axis, p, c.lo, c.hi, z0, c.z0, way, skin.col);
                face(b, fr, axis, p, c.lo, c.hi, c.z1.min(head), z1, way, skin.col);
                u = c.hi;
            }
            face(b, fr, axis, p, u, u1, z0, z1, way, skin.col);
        }
    }
    b.mat = sides.mat;
    b.grain = sides.grain;
    for n in 0..h.cuts.len() {
        let c = h.cuts[n];
        if c.floor != k {
            continue;
        }
        let across = if c.along_i { FACE_A } else { FACE_F };
        let z1 = c.z1.min(head);
        face(b, fr, across, c.lo, c.t0, c.t1, c.z0, z1, 1.0, sides.col);
        face(b, fr, across, c.hi, c.t0, c.t1, c.z0, z1, -1.0, sides.col);
        let q = if c.along_i { [c.lo, c.hi, c.t0, c.t1] } else { [c.t0, c.t1, c.lo, c.hi] };
        face(b, fr, FACE_H, c.z0, q[0], q[1], q[2], q[3], 1.0, sides.col);
        face(b, fr, FACE_H, z1, q[0], q[1], q[2], q[3], -1.0, sides.col);
    }
    b.grain = was;
}

// The underside of a gabled roof whose ridge runs along `a`, and the insides of its gables: from (`half_a`, `eave_f`) at height `eave` up to
// `ridge`; the gables stand at `gable_a` and are `gable_f` wide at height `foot`.
fn loft(b: &mut Batch, fr: &Frame, half_a: f64, eave_f: f64, eave: f64, ridge: f64, gable_a: f64, gable_f: f64, foot: f64, under: &Skin, wall: &Skin) {
    b.mat = under.mat;
    let above = fr.at(0.0, 0.0, ridge + 200.0);
    for sg in [-1.0, 1.0] {
        let f = sg * eave_f;
        quad_pts(b, fr.at(-half_a, f, eave), fr.at(half_a, f, eave), fr.at(half_a, 0.0, ridge), fr.at(-half_a, 0.0, ridge), above, under.col);
    }
    b.mat = wall.mat;
    for sg in [-1.0, 1.0] {
        let a = sg * gable_a;
        tri_pts(b, fr.at(a, -gable_f, foot), fr.at(a, gable_f, foot), fr.at(a, 0.0, ridge), fr.at(a + sg * 50.0, 0.0, foot), wall.col);
    }
}

// The dim room behind an open door, from afar.
fn dim(pal: &Pal, s: &HouseSpec) -> Skin {
    Skin { mat: MAT_PLASTER | MAT_INDOOR | if s.civic == CONTROL { MAT_LIT } else { 0 }, col: pal.hex(0x6e5a48), grain: GRAIN_NONE }
}

// ---- the control tower ----------------------------------------------------------------------------------------------------

// The outside of the shaft, painted in the tower's bands.
pub(crate) fn shaft_face(b: &mut Batch, fr: &Frame, h: &HouseWalk, pal: &Pal, axis: usize, p: f64, u0: f64, u1: f64, lo: f64, hi: f64, dir: f64) {
    if pal.rich {
        oldbase::shaft_face(b, fr, pal, &h.spec, axis, p, u0, u1, lo, hi, dir);
        return;
    }
    b.mat = MAT_PLASTER;
    for q in 0..TOWER_CAB {
        let foot = h.spec.base - SOLE + TOWER[q][0];
        face(b, fr, axis, p, u0, u1, lo.max(foot), hi.min(foot + TOWER[q][1]), dir, tower_paint(pal, q));
    }
}

// The tower with its stair and cab, up to the roof. False if it is to be drawn closed.
pub fn add_control(b: &mut Batch, ctx: &Ctx, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, ask: &Ask, open: &mut Vec<HouseWalk>) -> bool {
    let (mut h, slot) = match open_up(ctx, pal, s, ask) {
        Some(q) => q,
        None => return false,
    };
    let fr = frame_of(s, ox, oy);
    let before = b.colors.len();
    interior::draw(b, pal, &fr, &h, &slot.plan, MAT_PLASTER); // all but the cab
    crate::town::draw_pieces(b, pal, &h, &slot.pieces, ox, oy);
    if pal.rich {
        oldbase::cab(b, &fr, &h, pal);
        oldbase::strips_inside(b, &fr, pal, s);
        nightlights::mark_rooms(b, before, &h, &slot.plan, ox, oy);
    } else {
        add_cab(b, &fr, &h, pal);
    }
    h.tris = (b.colors.len() - before) as u32;
    open.push(h);
    true
}

fn add_cab(b: &mut Batch, fr: &Frame, h: &HouseWalk, pal: &Pal) {
    let k = h.storeys - 1;
    let (a0, a1, f0, f1) = h.foot(k);
    let floor = h.floor_z(k);
    let under = h.ceil_z(k - 1);
    let white = Skin { mat: MAT_PLASTER, col: pal.trim, grain: GRAIN_NONE };
    let room = Skin { mat: MAT_PLASTER | MAT_INDOOR, col: pal.hex(0xcfc8ba), grain: GRAIN_NONE };
    shell(b, fr, h, k, OUTER_T, [under, h.top()], h.ceil_z(k), h.ceil_z(k), h.top(), &white, &room, &room);
    b.mat = MAT_PLASTER | MAT_INDOOR;
    face(b, fr, FACE_H, h.ceil_z(k), a0, a1, f0, f1, -1.0, pal.hex(0xf4f0e6));
    b.mat = MAT_WOOD | MAT_INDOOR;
    for n in 0..h.floors.len() {
        let q = h.floors[n];
        if q.z1 == floor {
            face(b, fr, FACE_H, floor, q.a0, q.a1, q.f0, q.f1, 1.0, pal.hex(0x957a60));
        }
    }
    // the edge of the floor round the stair hole
    b.mat = MAT_PLAIN | MAT_INDOOR;
    for n in 0..h.stairs.len() {
        let q = h.stairs[n].b;
        if h.stairs[n].floor + 1 == k {
            face(b, fr, FACE_A, q.a0, q.f0, q.f1, under, floor, 1.0, pal.trim);
            face(b, fr, FACE_A, q.a1, q.f0, q.f1, under, floor, -1.0, pal.trim);
            face(b, fr, FACE_F, q.f0, q.a0, q.a1, under, floor, 1.0, pal.trim);
            face(b, fr, FACE_F, q.f1, q.a0, q.a1, under, floor, -1.0, pal.trim);
        }
    }
    // what stands out over the shaft, from below
    b.mat = MAT_PLASTER;
    face(b, fr, FACE_H, under, a0, a1, f0, h.f0, -1.0, pal.trim);
    face(b, fr, FACE_H, under, a0, a1, h.f1, f1, -1.0, pal.trim);
    face(b, fr, FACE_H, under, a0, h.a0, h.f0, h.f1, -1.0, pal.trim);
    face(b, fr, FACE_H, under, h.a1, a1, h.f0, h.f1, -1.0, pal.trim);
}

// The front door of a tower drawn closed, where the open one has it, with its frame and steps.
pub fn control_front(b: &mut Batch, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, ask: &Ask) {
    let fr = frame_of(s, ox, oy);
    let f = s.front_b;
    let sill = s.base + GROUND_UP;
    let top = sill + s.door_h() - 1.0;
    let w = FRONT_HALF - 1.0;
    if ask.ajar(s) {
        let q = dim(pal, s);
        b.mat = q.mat;
        fr.cuboid(b, -w, w, f - 1.0, f + 0.5, sill, top, q.col);
    } else {
        b.mat = MAT_WOOD;
        fr.cuboid(b, -w, w, f - 1.0, f + 2.5, sill, top, pal.door);
    }
    b.mat = MAT_PLAIN;
    fr.cuboid(b, -w - 6.0, -w, f - 1.0, f + 5.0, sill, top + 6.0, pal.trim);
    fr.cuboid(b, w, w + 6.0, f - 1.0, f + 5.0, sill, top + 6.0, pal.trim);
    fr.cuboid(b, -w, w, f - 1.0, f + 5.0, top, top + 6.0, pal.trim);
    b.mat = MAT_CONCRETE;
    stairlooks::doorstep(b, &fr, -FRONT_HALF - 17.0, FRONT_HALF + 17.0, f, f + 30.0, s.base - 12.0, sill, pal.kerb);
    stairlooks::doorstep(b, &fr, -FRONT_HALF - 17.0, FRONT_HALF + 17.0, f + 28.5, f + 46.0, s.base - 12.0, sill - 9.0, pal.kerb);
}

// ---- the hangar -----------------------------------------------------------------------------------------------------------

// What the hangar is clad in: sheet iron in the richer look.
pub(crate) fn hangar_skin(pal: &Pal) -> u8 {
    if pal.rich { MAT_TILE } else { MAT_SIDING }
}

// The hangar's walls inside and out, its floor and the inside of its roof. False if it is to be drawn closed.
pub fn add_hangar(b: &mut Batch, ctx: &Ctx, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, ask: &Ask, open: &mut Vec<HouseWalk>) -> bool {
    let (mut h, slot) = match open_up(ctx, pal, s, ask) {
        Some(q) => q,
        None => return false,
    };
    let fr = frame_of(s, ox, oy);
    let before = b.colors.len();
    let top = h.top();
    let wall = pal.walls[1];
    let outside = Skin { mat: hangar_skin(pal), col: wall, grain: crate::town::weathered(pal, s, top + HANGAR_RISE) };
    // (from inside one sees the bare sheets on their steel)
    let (inside, under) = if pal.rich { (pal.hex(0x8a8b83), pal.hex(0x75766f)) } else { (wall.scaled(0.85), pal.hex(0x8a7a66)) };
    let inside = Skin { mat: hangar_skin(pal) | MAT_INDOOR, col: inside, grain: GRAIN_NONE };
    let under = Skin { mat: if pal.rich { MAT_TILE } else { MAT_WOOD } | MAT_INDOOR, col: under, grain: GRAIN_NONE };
    shell(b, &fr, &h, 0, OUTER_T, [h.floor_y, top], top + 3.0, top, top, &outside, &inside, &inside);
    loft(b, &fr, s.w * 0.5, s.d * 0.5, top - 0.5, top + HANGAR_RISE - 1.0, s.w * 0.5 - OUTER_T, s.d * 0.5, top, &under, &inside);
    // the trusses: a tie beam and a king post each
    if pal.rich {
        b.mat = MAT_PLAIN | MAT_INDOOR;
    }
    for k in 0..5 {
        let a = ((k as f64) - 2.0) * 200.0;
        fr.cuboid(b, a - 5.0, a + 5.0, h.f0 + OUTER_T, h.f1 - OUTER_T, top - 10.0, top, under.col);
        fr.cuboid(b, a - 4.0, a + 4.0, -5.0, 5.0, top, top + HANGAR_RISE - 6.0, under.col);
    }
    b.mat = MAT_PLASTER | MAT_INDOOR; // (concrete indoors is drawn as tiles)
    let grey = pal.hex(0x9b9a93);
    face(b, &fr, FACE_H, h.floor_z(0), h.a0 + OUTER_T, h.a1 - OUTER_T, h.f0 + OUTER_T, h.f1 - OUTER_T, 1.0, grey);
    interior::steps(b, &fr, &h, pal);
    crate::town::draw_pieces(b, pal, &h, &slot.pieces, ox, oy);
    if !ask.doors.worked {
        gate(b, &fr, pal, s, 1.0, wood(pal, s));
    }
    h.tris = (b.colors.len() - before) as u32;
    open.push(h);
    true
}

// The two leaves of the big door, slid apart by `t` of their way (0 shut, 1 open). They hang outside the front wall.
pub(crate) fn gate(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, t: f64, wood: Color) {
    let pad = s.base + GROUND_UP - HANGAR_UP;
    let f = s.front_b;
    for sg in [-1.0, 1.0] {
        let near = sg * (0.5 + (GATE_HALF - 0.5) * t);
        let far = near + sg * (LEAF_W - 0.5);
        b.mat = MAT_WOOD;
        let was = b.grain;
        if pal.rich {
            // (sheet iron on a frame)
            b.mat = MAT_TILE;
            b.grain = roompaint::foot_byte(pad);
        }
        fr.cuboid(b, near.min(far), near.max(far), f + 1.5, f + 6.0, pad + 7.0, pad + GATE_TOP, wood);
        b.grain = was;
        // the pull
        b.mat = MAT_PLAIN;
        let u = near + sg * 14.0;
        fr.cuboid(b, u - 2.0, u + 2.0, f + 6.0, f + 9.0, pad + 36.0, pad + 58.0, wood.scaled(0.45));
    }
}

// The rail the leaves hang on, near and far; and, of a hangar drawn closed, the leaves as they stand.
pub fn hangar_front(b: &mut Batch, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, ask: &Ask, closed: bool) {
    let fr = frame_of(s, ox, oy);
    let pad = s.base + GROUND_UP - HANGAR_UP;
    let f = s.front_b;
    b.mat = MAT_PLAIN;
    fr.cuboid(b, s.w * -0.5, s.w * 0.5, f - 1.0, f + 8.0, pad + GATE_TOP, pad + GATE_TOP + 8.0, if pal.rich { roompaint::tin(pal) } else { pal.trim });
    if pal.rich && crate::upkeep::left(pal) {
        hangar_patches(b, &fr, pal, s);
    }
    if !closed {
        return;
    }
    let ajar = ask.ajar(s);
    gate(b, &fr, pal, s, if ajar { 1.0 } else { 0.0 }, wood(pal, s));
    if ajar {
        let q = dim(pal, s);
        b.mat = q.mat;
        fr.cuboid(b, -GATE_HALF, GATE_HALF, f - 1.0, f + 0.5, pad + 7.0, pad + GATE_TOP, q.col);
    }
}

// Sheets that have been replaced by others, from wherever.
fn hangar_patches(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let w = Walls::of(fr, s);
    let was = crate::oldtrade::weather(b, MAT_TILE, s.base);
    for (side, along, z, wide, col) in [(1, 0.22, 12.0, 74.0, 0x8c6c58), (1, 0.61, 60.0, 56.0, 0x9a9c94), (2, 0.34, 26.0, 62.0, 0x748078), (3, 0.70, 8.0, 80.0, 0x8c6c58)] {
        let (lo, hi) = if side < 2 { (w.a[0], w.a[1]) } else { (w.f[0], w.f[1]) };
        let u = lo + (hi - lo) * along;
        w.flat(b, side, [u - wide * 0.5, u + wide * 0.5], [s.base + z, s.base + z + 58.0], 0.7, pal.hex(col));
    }
    b.grain = was;
    b.mat = MAT_PLAIN;
}

// ---- the huts of a compound ----------------------------------------------------------------------------------------------

pub const ARCH_RISE: f64 = 120.0; // the store's roof over its walls
const ARCH_PARTS: usize = 8;

// The roof: the gatehouse's flat slab, or the store's arch of corrugated sheet with its two ends, ribs and all.
fn hut_roof(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let top = s.base + height(s);
    let (hw, hd) = (s.w * 0.5, s.d * 0.5);
    if s.civic == GATEHOUSE && pal.rich {
        gatehouse(b, fr, pal, s);
        return;
    }
    if s.civic == GATEHOUSE {
        b.mat = MAT_CONCRETE;
        fr.cuboid(b, -hw - 10.0, hw + 10.0, -hd - 10.0, hd + 22.0, top + 0.6, top + 8.0, pal.hex(0x4c5841));
        return;
    }
    let sheet = pal.hex(if pal.rich { 0x9aa092 } else { 0x8b9287 });
    let rib = pal.hex(if pal.rich { 0x76685a } else { 0x6d746a });
    let gable = pal.hex(if pal.rich { 0x8e9286 } else { 0x7a8176 });
    let was = b.grain;
    let skin = if pal.rich {
        b.grain = roompaint::foot_byte(s.base + GROUND_UP);
        MAT_TILE
    } else {
        MAT_SIDING
    };
    // a point of the arch, `over` outside the walls
    let arc = |k: usize, over: f64| {
        let t = (k as f32) * (3.1415927 / (ARCH_PARTS as f32));
        (-(hw + over) * (cos(t) as f64), top - 2.0 + (ARCH_RISE + over) * (sin(t) as f64))
    };
    let inside = fr.at(0.0, 0.0, top);
    for k in 0..ARCH_PARTS {
        let (a0, h0) = arc(k, 8.0);
        let (a1, h1) = arc(k + 1, 8.0);
        b.mat = skin;
        quad_pts(b, fr.at(a0, -hd - 8.0, h0), fr.at(a1, -hd - 8.0, h1), fr.at(a1, hd + 8.0, h1), fr.at(a0, hd + 8.0, h0), inside, if pal.rich && k == 2 { pal.hex(0x8c7060) } else if k % 2 == 0 { sheet } else { sheet.scaled(0.95) });
        for q in 0..5 {
            let f = -hd - 8.0 + (q as f64) * (s.d + 16.0) * 0.25;
            let (c0, g0) = arc(k, 11.0);
            let (c1, g1) = arc(k + 1, 11.0);
            b.mat = MAT_PLAIN;
            quad_pts(b, fr.at(c0, f - 4.0, g0), fr.at(c1, f - 4.0, g1), fr.at(c1, f + 4.0, g1), fr.at(c0, f + 4.0, g0), inside, rib);
        }
        let (e0, j0) = arc(k, 0.0);
        let (e1, j1) = arc(k + 1, 0.0);
        b.mat = skin;
        for f in [-hd, hd] {
            tri_pts(b, fr.at(0.0, f, top - 2.0), fr.at(e0, f, j0), fr.at(e1, f, j1), fr.at(0.0, f * 0.5, top), gable);
        }
    }
    b.grain = was;
    if pal.rich {
        let w = Walls::of(fr, s);
        crate::oldtrade::blocked(b, &w, pal, 1, -hw * 0.42, s.base + GROUND_UP + 30.0, 22.0, 30.0, false);
        crate::oldtrade::meter(b, &w, pal, 0, hw * 0.6, s.base + GROUND_UP + 36.0);
        b.mat = MAT_PLAIN;
    }
}

// The gatehouse's roof in the richer look: a thin slab under tin, a gutter and its pipe; a meter box and a window that was bricked up.
fn gatehouse(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let top = s.base + height(s);
    let (hw, hd) = (s.w * 0.5, s.d * 0.5);
    let was = crate::oldtrade::weather(b, MAT_CONCRETE, top - 150.0);
    fr.cuboid(b, -hw - 5.0, hw + 5.0, -hd - 5.0, hd + 22.0, top + 0.6, top + 5.5, pal.hex(0x8b877a));
    b.grain = was;
    b.mat = MAT_PLAIN;
    let tin = roompaint::tin(pal);
    fr.cuboid(b, -hw - 6.5, hw + 6.5, -hd - 6.5, hd + 23.5, top + 5.5, top + 7.5, tin);
    let w = Walls::of(fr, s);
    w.block(b, 1, [-hw - 6.0, hw + 6.0], [5.0, 9.0], [top - 2.0, top + 2.0], tin);
    crate::oldtrade::pipe(b, &w, pal, 1, hw - 8.0, s.base, top - 2.0);
    crate::oldtrade::meter(b, &w, pal, 0, -hw * 0.66, s.base + GROUND_UP + 36.0);
    crate::oldtrade::blocked(b, &w, pal, 1, -hw * 0.62, s.base + GROUND_UP + 36.0, 14.0, 28.0, true);
    crate::oldtrade::posters(b, &w, pal, s, 0, hw * 0.62, s.base + GROUND_UP + 30.0);
    b.mat = MAT_PLAIN;
}

// A hut with its room, if the chunk is to have it and the plan is there. False if it is to be drawn closed.
fn add_open_hut(b: &mut Batch, ctx: &Ctx, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, ask: &Ask, open: &mut Vec<HouseWalk>) -> bool {
    let (mut h, slot) = match open_up(ctx, pal, s, ask) {
        Some(q) => q,
        None => return false,
    };
    let fr = frame_of(s, ox, oy);
    let before = b.colors.len();
    interior::draw(b, pal, &fr, &h, &slot.plan, if s.civic == STORE { MAT_SIDING } else { MAT_PLASTER });
    crate::town::draw_pieces(b, pal, &h, &slot.pieces, ox, oy);
    if pal.rich {
        nightlights::mark_rooms(b, before, &h, &slot.plan, ox, oy);
    }
    h.tris = (b.colors.len() - before) as u32;
    open.push(h);
    true
}

// A hut as its chunk draws it: open, or closed with its door and windows where the open one has them; and its roof.
pub fn add_hut(b: &mut Batch, ctx: &Ctx, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, ask: &Ask, open: &mut Vec<HouseWalk>) {
    let fr = frame_of(s, ox, oy);
    hut_roof(b, &fr, pal, s);
    if ask.houses && add_open_hut(b, ctx, pal, ox, oy, s, ask, open) {
        return;
    }
    let (hw, hd) = (s.w * 0.5, s.d * 0.5);
    let top = s.base + height(s);
    let wall = crate::civic::wall_colour(pal, s);
    let inside = fr.at(0.0, 0.0, s.base + 40.0);
    b.mat = if s.civic == STORE { MAT_SIDING } else { MAT_PLASTER };
    let was = b.grain;
    if pal.rich {
        b.grain = crate::town::weathered(pal, s, top);
    }
    let c = [(-hw, -hd), (hw, -hd), (hw, hd), (-hw, hd)];
    for i in 0..4 {
        let (p, q) = (c[i], c[(i + 1) % 4]);
        quad_pts(b, fr.at(p.0, p.1, s.base - SOLE), fr.at(q.0, q.1, s.base - SOLE), fr.at(q.0, q.1, top), fr.at(p.0, p.1, top), inside, wall);
    }
    b.grain = was;
    let p = hut_plan(s);
    for j in 0..p.floors[0].openings.len() {
        let o = p.floors[0].openings[j];
        if o.kind != OPEN_WINDOW {
            continue;
        }
        let (side, start, scale) = if o.along_i {
            (if o.at == 0.0 { 1 } else { 0 }, -hw, s.w / p.cw as f64)
        } else {
            (if o.at == 0.0 { 3 } else { 2 }, -hd, s.d / p.ch as f64)
        };
        crate::town::rich_window(b, &fr, pal, s, side, start + (o.from + o.to) * scale * 0.5, s.base + 44.0, (o.to - o.from) * scale * 0.5, 38.0, ask.inner);
    }
    let ajar = ask.doors.worked && ask.doors.front_open(s);
    let col = if ajar { pal.hex(0x252524) } else { pal.door };
    b.mat = if ajar { MAT_PLAIN } else { MAT_WOOD };
    let u = FRONT_HALF - 1.0;
    fr.cuboid(b, -u, u, hd - 1.0, hd + 2.5, s.base + GROUND_UP, s.base + GROUND_UP + s.door_h() - 1.0, col);
    b.mat = MAT_CONCRETE;
    stairlooks::doorstep(b, &fr, -FRONT_HALF - 17.0, FRONT_HALF + 17.0, hd, hd + 30.0, s.base - 12.0, s.base + GROUND_UP, pal.kerb);
}

// ---- the sheds ------------------------------------------------------------------------------------------------------------

// The shed standing at (x, y) with its front (along (fx, fy)) towards the house, on ground of height `g` in its middle and `high` at the
// most; `tint` picks its colours (townprops.rs). None: the ground rises too much for its floor.
pub fn shed_spec(x: f64, y: f64, fx: f64, fy: f64, w: f64, d: f64, g: f64, high: f64, tint: u8) -> Option<HouseSpec> {
    let rise = (high - g).max(0.0);
    if rise > SHED_SLOPE {
        return None;
    }
    Some(HouseSpec { civic: SHED, lcx: x, lcy: y, fx: fx, fy: fy, w: w, d: d, front_b: d * 0.5, shift: 0.0, storeys: 1, wi: tint as usize, ri: 0, pitched: true, ridge_lat: true, base: g + rise + SHED_UP - GROUND_UP, door_side: 0 })
}

// A shed's walls, floor and door. `foot`: where its walls begin; `before`: the ground before its door.
fn shed_walk(s: &HouseSpec, foot: f64, before: f64, rich: bool, doors: &Doors) -> HouseWalk {
    let mut h = HouseWalk::empty(s, foot, rich);
    let (a0, a1, f0, f1) = h.foot(0);
    h.ring(0, a0, a1, f0, f1, SHED_T);
    let floor = h.floor_z(0);
    let door = Cut { floor: 0, door: true, front: true, along_i: true, lo: SHED_DOOR[0], hi: SHED_DOOR[1], t0: f1 - SHED_T, t1: f1, z0: floor, z1: floor + SHED_DOOR_H, side: 1 };
    h.cuts.push(door);
    h.cuts.push(Cut { floor: 0, door: false, front: false, along_i: true, lo: SHED_WINDOW[0], hi: SHED_WINDOW[1], t0: f1 - SHED_T, t1: f1, z0: floor + 28.0, z1: floor + 48.0, side: 1 });
    h.build_columns();
    h.add_solid();
    // its door opens outwards: there is no room for a leaf inside
    let leaf = Block::new(door.hi, door.hi + 3.0, f1, f1 + door.hi - door.lo - 2.0, door.z0 + 0.5, door.z1 - 1.0);
    if doors.worked {
        h.hang(doors, 0, 1.0, 1.0, false, leaf, true);
    } else {
        h.leaves.push(WallRun { floor: 0, along_i: false, b: leaf });
        h.solid.push(leaf);
    }
    h.floors.push(Block::new(a0, a1, f0, f1, foot, floor));
    h.cover.push(Block::new(a0, a1, f0, f1, h.ceil_z(0), h.top() + 2.0));
    h.steps.push(DoorStep { side: 1, mid: (door.lo + door.hi) * 0.5, half: (door.hi - door.lo) * 0.5, face: f1, g: before.min(floor), n: 0 });
    h
}

// The colour of a door's wood: a shed's is its walls', darker.
pub fn wood(pal: &Pal, s: &HouseSpec) -> Color {
    if s.civic == HANGAR && pal.rich {
        pal.hex(0x8a9084) // (its leaves: what is left of green paint on iron)
    } else if s.civic == SHED {
        crate::townprops::shed_wall(pal, s.wi as u8).scaled(0.65)
    } else if s.civic == worldgen::civic::BUNKER_SHED {
        pal.hex(0x5c4c3a)
    } else {
        pal.door
    }
}

// A shed but for its roof. With its room when the chunk is built that way (true); else only the door and the window on the walls its caller
// draws. `g`: the ground in its middle, which its walls and roof go by; `before`: the ground before its door.
pub fn add_shed(b: &mut Batch, pal: &Pal, ox: f64, oy: f64, s: &HouseSpec, g: f64, before: f64, ask: &Ask, open: &mut Vec<HouseWalk>) -> bool {
    let fr = frame_of(s, ox, oy);
    let floor = s.base + GROUND_UP;
    let f = s.front_b;
    let col = crate::townprops::shed_wall(pal, s.wi as u8);
    if !ask.inner {
        if pal.rich {
            return false; // (oldshed.rs draws them)
        }
        if ask.ajar(s) && ask.doors.worked {
            let q = dim(pal, s);
            b.mat = q.mat;
            fr.cuboid(b, SHED_DOOR[0] + 1.0, SHED_DOOR[1] - 1.0, f - 1.0, f + 0.5, floor, floor + SHED_DOOR_H - 1.0, q.col);
        } else {
            b.mat = MAT_WOOD;
            fr.cuboid(b, SHED_DOOR[0] + 1.0, SHED_DOOR[1] - 1.0, f - 1.0, f + 2.5, floor, floor + SHED_DOOR_H - 1.0, wood(pal, s));
        }
        b.mat = MAT_GLASS;
        fr.cuboid(b, SHED_WINDOW[0], SHED_WINDOW[1], f - 1.0, f + 1.0, floor + 28.0, floor + 48.0, pal.glass);
        return false;
    }
    let mut h = shed_walk(s, g - SOLE, before, pal.rich, ask.doors);
    let first = b.colors.len();
    let top = g + SHED_WALL;
    let outside = Skin { mat: MAT_SIDING, col: if pal.rich { col.scaled(0.5) } else { col }, grain: GRAIN_NONE };
    let inside = Skin { mat: MAT_WOOD | MAT_INDOOR, col: col.scaled(0.9), grain: GRAIN_NONE };
    shell(b, &fr, &h, 0, SHED_T, [g - SOLE, top], top + 3.0, top, top, &outside, &inside, &inside);
    loft(b, &fr, h.a1 + 6.0, h.f1 + 7.0, top - 5.0, g + SHED_RIDGE + 3.0, h.a1 - SHED_T, h.f1, top, &inside, &inside);
    b.mat = MAT_WOOD | MAT_INDOOR;
    face(b, &fr, FACE_H, floor, h.a0 + SHED_T, h.a1 - SHED_T, h.f0 + SHED_T, h.f1 - SHED_T, 1.0, pal.hex(0x7d6850));
    if floor - before > 5.0 {
        interior::steps(b, &fr, &h, pal); // else its floor is on the grass
    }
    b.mat = MAT_WOOD;
    for n in 0..h.leaves.len() {
        let k = h.leaves[n].b;
        fr.cuboid(b, k.a0, k.a1, k.f0, k.f1, k.z0, k.z1, wood(pal, s));
    }
    h.tris = (b.colors.len() - first) as u32;
    open.push(h);
    true
}
