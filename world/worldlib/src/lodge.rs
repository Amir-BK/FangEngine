// lodge - the ski lodge in an island's mountains (docs/design/mountains.md): one house of dark timber boards, its gable and a long balcony to
// the valley, where the snow begins. worldgen's skilift.rs says where, and which way the cable car behind it goes. Downstairs a hall over the
// whole front with a fireplace, a kitchen and the room for the skis behind it; upstairs five bedrooms and a bathroom off a landing.
// Its code is worldgen's (civic.rs); worldlib's civic.rs hands it on to here.
//
// Places are the plan's, in units: x along the front from the end at `a` = shift - w/2, y from the back wall to the front. The kitchen, the
// bedrooms and the bathroom are homes' rooms, which worldgen furnishes: rooms on whole cells of 16, walls on half ones, as flats.rs has them.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_INDOOR, MAT_ROCK, MAT_SIDING, MAT_WOOD};
use fang::color::Color;
use worldgen::civic::LODGE;
use worldgen::furnish::{furnish_room, Piece, ARMCHAIR, BOOKSHELF, CHAIR, COAT_STAND, COFFEE_TABLE, COUNTER, DRESSER, OF_SEED, PLANT, SOFA, TABLE, WARDROBE};
use worldgen::hash::mix;
use worldgen::houseplan::{FORM_STRAIGHT, Floor, HousePlan, Opening, Room, Stair, Wall, OPEN_BACK, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW, ROOM_BATHROOM, ROOM_BEDROOM, ROOM_KITCHEN};

use crate::civic::SERVICE;
use crate::gfx::Pal;
use crate::housewalk::{to_world, Block, HouseWalk, GROUND_UP, OUTER_T};
use crate::obstacle::{Obstacle, KIND_BOX, KIND_STAND};
use crate::shapes::quad_pts;
use crate::town::{rich_window, Frame, HouseSpec};

pub const HALL: u8 = SERVICE + LODGE; // the kinds of its own rooms: the hall with the stair, the landing over it, the room for the skis
pub const LANDING: u8 = SERVICE + 35;
pub const SKIS: u8 = SERVICE + 36;

const CELL: f64 = 16.0;
const CW: i32 = 36;
const CH: i32 = 40;
const LEFT: f64 = 13.5; // the walls to either side of the stair, in cells
const RIGHT: f64 = 22.5;
const ROW: f64 = 15.5; // the wall behind the hall
const STAIR: [f64; 2] = [96.0, 272.0]; // where the flight's head and foot are
const SILL: f64 = 44.0; // a window's above its storey's foot, and its height
const GLASS: f64 = 38.0;

const HEARTH: [f64; 4] = [OUTER_T, 46.0, 400.0, 500.0]; // the fireplace: x and y
const BALCONY_HALF: f64 = 262.0;
const BALCONY_OUT: f64 = 46.0;
const BALCONY_RAIL: f64 = 28.0;
const POSTS: [f64; 4] = [-252.0, -96.0, 96.0, 252.0]; // under the balcony's edge, from the middle

const TIMBER: u32 = 0x4a3524;
const RAIL: u32 = 0x6d4a2c;
const STONE: u32 = 0x8b877e;

pub fn is(civic: u8) -> bool {
    civic == LODGE
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    s.storeys = 2;
    s.pitched = true;
    s.ridge_lat = false; // a gable to the valley
    s.ri = s.ri % 2;
    s
}

pub fn wall_colour(pal: &Pal, s: &HouseSpec) -> Color {
    // (in the richer look grey with weather: the boards can be made out in the shade)
    let tones: [u32; 2] = if pal.rich { [0xc0b29c, 0xb2a692] } else { [0x776046, 0x68523c] };
    pal.hex(tones[s.wi % 2])
}

// A steeper roof than a house's (town.rs, roof_rise): a step of the distant houses' (farhouses.rs), as its width and depth are.
pub fn rise(s: &HouseSpec) -> f64 {
    s.w * 0.375
}

struct Make {
    f: Floor,
}

impl Make {
    fn room(&mut self, kind: u8, rects: Vec<[f64; 4]>) {
        self.f.rooms.push(Room { kind: kind, rects: rects });
    }

    fn wall(&mut self, along: bool, at: f64, from: f64, to: f64) {
        self.f.walls.push(Wall { along_i: along, outer: false, at: at, from: from, to: to });
    }

    // `mid` and `half` in units along the wall, `at` in cells.
    fn hole(&mut self, kind: u8, along: bool, at: f64, mid: f64, half: f64, a: i32, b: i32) {
        self.f.openings.push(Opening { kind: kind, along_i: along, at: at, from: (mid - half) / CELL, to: (mid + half) / CELL, a: a, b: b });
    }
}

pub fn plan(_s: &HouseSpec) -> HousePlan {
    let (cw, ch) = (CW as f64, CH as f64);
    let mid = cw * CELL * 0.5;
    let empty = || Make { f: Floor { rooms: Vec::new(), walls: Vec::new(), openings: Vec::new(), stairs: Vec::new() } };
    // downstairs: 0 the hall and the stair behind it, 1 the kitchen, 2 the skis
    let mut g = empty();
    g.room(HALL, vec![[0.0, 15.0, cw, ch], [13.0, 0.0, 22.0, 15.0]]);
    g.room(ROOM_KITCHEN, vec![[0.0, 0.0, 13.0, 15.0]]);
    g.room(SKIS, vec![[22.0, 0.0, cw, 15.0]]);
    g.wall(true, ROW, 0.0, LEFT);
    g.wall(true, ROW, RIGHT, cw);
    g.wall(false, LEFT, 0.0, ROW);
    g.wall(false, RIGHT, 0.0, ROW);
    g.f.stairs.push(Stair { rect: [LEFT, STAIR[0] / CELL, LEFT + 60.0 / CELL, STAIR[1] / CELL], up: 0, form: FORM_STRAIGHT });
    g.hole(OPEN_FRONT, true, ch, mid, 21.0, 0, -1);
    g.hole(OPEN_BACK, true, 0.0, mid, 21.0, 0, -1);
    g.hole(OPEN_INNER, true, ROW, 160.0, 21.0, 1, 0);
    g.hole(OPEN_INNER, true, ROW, 420.0, 21.0, 2, 0);
    for x in [80.0, 184.0, 392.0, 496.0] {
        g.hole(OPEN_WINDOW, true, ch, x, 36.0, 0, -1);
    }
    for y in [330.0, 568.0] {
        g.hole(OPEN_WINDOW, false, 0.0, y, 26.0, 0, -1);
        g.hole(OPEN_WINDOW, false, cw, y, 26.0, 0, -1);
    }
    g.hole(OPEN_WINDOW, false, cw, 449.0, 26.0, 0, -1);
    g.hole(OPEN_WINDOW, true, 0.0, 108.0, 24.0, 1, -1);
    g.hole(OPEN_WINDOW, false, cw, 124.0, 18.0, 2, -1);
    // upstairs: 0 the landing, 1 to 3 the rooms at x = 0 from the back, 4 to 6 the others; 5 is the bathroom
    let mut u = empty();
    u.room(LANDING, vec![[13.0, 0.0, 22.0, ch]]);
    u.room(ROOM_BEDROOM, vec![[0.0, 0.0, 13.0, 14.0]]);
    u.room(ROOM_BEDROOM, vec![[0.0, 14.0, 13.0, 27.0]]);
    u.room(ROOM_BEDROOM, vec![[0.0, 27.0, 13.0, ch]]);
    u.room(ROOM_BEDROOM, vec![[22.0, 0.0, cw, 14.0]]);
    u.room(ROOM_BATHROOM, vec![[22.0, 14.0, cw, 21.0]]);
    u.room(ROOM_BEDROOM, vec![[22.0, 21.0, cw, ch]]);
    u.wall(false, LEFT, 0.0, ch);
    u.wall(false, RIGHT, 0.0, ch);
    for at in [14.5, 27.5] {
        u.wall(true, at, 0.0, LEFT);
    }
    for at in [14.5, 21.5] {
        u.wall(true, at, RIGHT, cw);
    }
    // (the first room's door is behind the stair's head: along the flight there is no floor before that wall)
    for (n, y) in [(1, 54.0), (2, 340.0), (3, 490.0)] {
        u.hole(OPEN_INNER, false, LEFT, y, 21.0, n, 0);
    }
    for (n, y) in [(4, 54.0), (5, 288.0), (6, 400.0)] {
        u.hole(OPEN_INNER, false, RIGHT, y, 21.0, n, 0);
    }
    for (n, x) in [(3, 108.0), (0, mid), (6, 468.0)] {
        u.hole(OPEN_WINDOW, true, ch, x, 30.0, n, -1);
    }
    for (n, x) in [(1, 108.0), (0, mid), (4, 468.0)] {
        u.hole(OPEN_WINDOW, true, 0.0, x, 24.0, n, -1);
    }
    for (n, y) in [(1, 124.0), (2, 336.0), (3, 560.0)] {
        u.hole(OPEN_WINDOW, false, 0.0, y, 20.0, n, -1);
    }
    for (n, y, half) in [(4, 124.0, 20.0), (5, 288.0, 12.0), (6, 490.0, 24.0)] {
        u.hole(OPEN_WINDOW, false, cw, y, half, n, -1);
    }
    HousePlan { cw: CW, ch: CH, floors: vec![g.f, u.f] }
}

// The hall: a sofa and two armchairs round the fire, a counter with its shelf by the ski room, tables by the windows. The room for the
// skis: lockers and a bench to wax them on.
pub fn furnish(plan: &HousePlan, s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    let kind = plan.floors[floor].rooms[room].kind;
    if kind != HALL && kind != SKIS && kind != LANDING {
        furnish_room(plan, s.w, s.d, seed, floor, room, out);
        return;
    }
    let (w, d) = (s.w, s.d);
    let mut add = |kind: u8, x: f64, y: f64, wide: f64, deep: f64, high: f64, turn: u8| {
        let (hx, hy) = if turn % 2 == 0 { (wide * 0.5, deep * 0.5) } else { (deep * 0.5, wide * 0.5) };
        let tint = mix(seed, out.len() as u32);
        out.push(Piece { kind: kind, floor: floor, room: room, x: x, y: y, hx: hx, hy: hy, base: 0.0, height: high, turn: turn, blocks: true, house: seed, tint: tint, state: OF_SEED });
    };
    if kind == SKIS {
        for k in 0..3 {
            // (the third beyond the window at 124)
            let y = if k == 2 { 172.0 } else { 40.0 + (k as f64) * 40.0 };
            add(WARDROBE, w - OUTER_T - 11.0, y, 38.0, 20.0, 62.0, 3);
        }
        add(COUNTER, 440.0, OUTER_T + 14.0, 90.0, 26.0, 27.0, 0);
        return;
    }
    if kind == LANDING {
        // the landing over the hall, beside the stair: two armchairs with a coffee table between, and a bookshelf by the wall with no door
        add(ARMCHAIR, 318.0, 470.0, 30.0, 28.0, 25.0, 0);
        add(COFFEE_TABLE, 318.0, 510.0, 34.0, 20.0, 13.0, 0);
        add(ARMCHAIR, 318.0, 550.0, 30.0, 28.0, 25.0, 2);
        add(BOOKSHELF, 226.0, 590.0, 46.0, 12.0, 60.0, 1);
        add(BOOKSHELF, 350.0, 603.0, 46.0, 12.0, 60.0, 3);
        add(PLANT, 232.0, 420.0, 14.0, 14.0, 30.0, 0);
        add(DRESSER, 348.0, 170.0, 40.0, 17.0, 25.0, 3);
        return;
    }
    let fire = (HEARTH[2] + HEARTH[3]) * 0.5;
    add(SOFA, 142.0, fire, 68.0, 30.0, 28.0, 3);
    add(ARMCHAIR, 92.0, fire - 66.0, 30.0, 28.0, 25.0, 0);
    add(ARMCHAIR, 92.0, fire + 66.0, 30.0, 28.0, 25.0, 2);
    add(BOOKSHELF, 48.0, ROW * CELL + 12.5, 46.0, 12.0, 60.0, 0);
    add(COUNTER, 500.0, 336.0, 90.0, 26.0, 27.0, 3);
    add(BOOKSHELF, w - OUTER_T - 7.0, 384.0, 46.0, 12.0, 60.0, 3);
    for (x, y) in [(380.0, 470.0), (470.0, 470.0), (452.0, 566.0)] {
        add(TABLE, x, y, 62.0, 34.0, 25.0, 0);
        add(CHAIR, x - 14.0, y + 27.0, 15.0, 15.0, 30.0, 2);
        add(CHAIR, x + 14.0, y - 27.0, 15.0, 15.0, 30.0, 0);
    }
    add(COAT_STAND, 226.0, d - OUTER_T - 12.0, 12.0, 12.0, 54.0, 2);
}

// A block of the plan's x and y in the house's frame.
fn block(s: &HouseSpec, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> Block {
    let (a, f) = (s.shift - s.w * 0.5, s.front_b - s.d);
    Block::new(a + x0, a + x1, f + y0, f + y1, z0, z1)
}

// The fireplace, and the rack of skis along the inner wall of their room.
pub(crate) fn standing(s: &HouseSpec) -> [Block; 2] {
    let floor = s.base + GROUND_UP;
    let rack = RIGHT * CELL + 6.0;
    [block(s, HEARTH[0], HEARTH[1], HEARTH[2], HEARTH[3], floor, s.level(1) + GROUND_UP - 6.0), block(s, rack, rack + 14.0, 40.0, 190.0, floor, floor + 60.0)]
}

pub fn fit(h: &mut HouseWalk) {
    if !is(h.spec.civic) {
        return;
    }
    let s = h.spec;
    for b in standing(&s) {
        h.pieces.push(b);
    }
}

pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let [fire, rack] = standing(s);
    let floor = s.base + GROUND_UP;
    let mid = (fire.f0 + fire.f1) * 0.5;
    let stone = pal.hex(STONE);
    // the breast, open below: two sides, a lintel, and the soot behind
    b.mat = MAT_ROCK | MAT_INDOOR;
    fr.cuboid(b, fire.a0, fire.a1, fire.f0, mid - 24.0, floor, fire.z1, stone);
    fr.cuboid(b, fire.a0, fire.a1, mid + 24.0, fire.f1, floor, fire.z1, stone);
    fr.cuboid(b, fire.a0, fire.a1, mid - 24.0, mid + 24.0, floor + 36.0, fire.z1, stone);
    fr.cuboid(b, fire.a1, fire.a1 + 10.0, fire.f0 + 6.0, fire.f1 - 6.0, floor, floor + 3.0, stone.scaled(0.8));
    b.mat = MAT_PLAIN | MAT_INDOOR;
    fr.cuboid(b, fire.a0, fire.a0 + 4.0, mid - 24.0, mid + 24.0, floor, floor + 36.0, pal.hex(0x1d1a18));
    fr.cuboid(b, fire.a0, fire.a1, mid - 24.0, mid + 24.0, floor, floor + 1.0, pal.hex(0x2b2724));
    b.mat = MAT_WOOD | MAT_INDOOR;
    fr.cuboid(b, fire.a0, fire.a1 + 7.0, fire.f0 - 4.0, fire.f1 + 4.0, floor + 44.0, floor + 49.0, pal.hex(TIMBER));
    for (f, z, half) in [(mid - 7.0, 1.0, 13.0), (mid + 7.0, 1.0, 13.0), (mid, 7.0, 11.0)] {
        fr.cuboid(b, fire.a0 + 17.0 - half, fire.a0 + 17.0 + half, f - 3.0, f + 3.0, floor + z, floor + z + 6.0, pal.hex(0x3a2a1e));
    }
    // beams under the hall's ceiling
    for y in [330.0, 450.0, 570.0] {
        let q = block(s, if y == 450.0 { HEARTH[1] } else { OUTER_T }, s.w - OUTER_T, y - 5.0, y + 5.0, fire.z1 - 9.0, fire.z1);
        fr.cuboid(b, q.a0, q.a1, q.f0, q.f1, q.z0, q.z1, pal.hex(TIMBER));
    }
    // the skis, in pairs against two rails; some hooks are empty
    for z in [22.0, 48.0] {
        fr.cuboid(b, rack.a0, rack.a0 + 3.0, rack.f0, rack.f1, floor + z, floor + z + 4.0, pal.hex(RAIL));
    }
    let seed = mix(s.lcx.floor() as i32 as u32, s.lcy.floor() as i32 as u32);
    let paint: [u32; 5] = [0xb23a30, 0x2f5f8f, 0xd9b23c, 0xe6e2d6, 0x3b7a57];
    b.mat = MAT_PLAIN | MAT_INDOOR;
    for k in 0..9 {
        let roll = mix(seed, 60 + k);
        if roll % 3 == 0 {
            continue;
        }
        let f = rack.f0 + 10.0 + (k as f64) * 16.0;
        let high = 52.0 + (roll % 7) as f64;
        for g in [f - 2.4, f + 2.4] {
            fr.cuboid(b, rack.a0 + 3.4, rack.a0 + 4.6, g - 1.5, g + 1.5, floor + 0.3, floor + high, pal.hex(paint[(k * 2 + seed % 5) as usize % 5]));
        }
    }
}

pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    let p = plan(s);
    for k in 0..p.floors.len() {
        for o in p.floors[k].openings.iter() {
            if o.kind == OPEN_INNER {
                continue;
            }
            let (side, start) = if o.along_i {
                (if o.at == 0.0 { 1 } else { 0 }, s.shift - s.w * 0.5)
            } else {
                (if o.at == 0.0 { 3 } else { 2 }, s.front_b - s.d)
            };
            let u = start + (o.from + o.to) * CELL * 0.5;
            if o.kind == OPEN_WINDOW {
                rich_window(b, fr, pal, s, side, u, s.level(k as i32) + SILL, (o.to - o.from) * CELL * 0.5, GLASS, near);
            } else {
                crate::premises::closed_door(b, fr, pal, s, o.kind, u, near, ajar);
            }
        }
    }
}

// What the closed lodge and the open one both have: the roof, the chimney, the beams of the gable, the balcony with its posts, the shutters
// and the name.
pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    crate::town::roof_on(b, fr, pal, s, MAT_SIDING);
    let timber = pal.hex(if pal.rich { 0x6c6256 } else { TIMBER });
    let rail = pal.hex(if pal.rich { 0x8c7c68 } else { RAIL });
    let (a, f) = (s.shift, s.front_b);
    let top = s.top();
    let high = rise(s);
    let start = a - s.w * 0.5;
    // the chimney, over the fireplace
    let (cx, cf) = (start + 30.0, f - s.d + (HEARTH[2] + HEARTH[3]) * 0.5);
    b.mat = MAT_ROCK;
    fr.cuboid(b, cx - 20.0, cx + 20.0, cf - 28.0, cf + 28.0, top, top + high - 24.0, pal.hex(STONE));
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, cx - 24.0, cx + 24.0, cf - 32.0, cf + 32.0, top + high - 24.0, top + high - 17.0, pal.kerb);
    // the balcony: its floor, posts to the ground and the rail
    let floor = s.level(1) + GROUND_UP;
    b.mat = MAT_WOOD;
    fr.cuboid(b, a - BALCONY_HALF, a + BALCONY_HALF, f, f + BALCONY_OUT, floor - 8.0, floor - 2.0, rail);
    for p in POSTS {
        fr.cuboid(b, a + p - 5.0, a + p + 5.0, f + BALCONY_OUT - 12.0, f + BALCONY_OUT - 2.0, s.base - 30.0, floor - 8.0, timber);
    }
    let edge = f + BALCONY_OUT;
    fr.cuboid(b, a - BALCONY_HALF, a + BALCONY_HALF, edge - 4.0, edge, floor + BALCONY_RAIL - 4.0, floor + BALCONY_RAIL, timber);
    for e in [-BALCONY_HALF, BALCONY_HALF - 4.0] {
        fr.cuboid(b, a + e, a + e + 4.0, f, edge - 4.0, floor + BALCONY_RAIL - 4.0, floor + BALCONY_RAIL, timber);
        fr.cuboid(b, a + e + 1.0, a + e + 3.0, f, edge - 4.0, floor + 2.0, floor + 20.0, rail);
    }
    if pal.rich && crate::upkeep::left(pal) {
        // some of the rail's boards are gone
        for (u0, u1) in [(-BALCONY_HALF, -150.0), (-118.0, 92.0), (112.0, BALCONY_HALF)] {
            fr.cuboid(b, a + u0, a + u1, edge - 3.0, edge - 1.0, floor + 2.0, floor + 20.0, rail);
        }
    } else {
        fr.cuboid(b, a - BALCONY_HALF, a + BALCONY_HALF, edge - 3.0, edge - 1.0, floor + 2.0, floor + 20.0, rail);
    }
    // the beams of the gable
    let slope = high / (s.w * 0.5);
    let half = (high - 76.0) / slope;
    fr.cuboid(b, a - half, a + half, f, f + 4.0, top + 66.0, top + 76.0, timber);
    fr.cuboid(b, a - 5.0, a + 5.0, f, f + 4.0, top + 76.0, top + high - 8.0, timber);
    fr.cuboid(b, a - s.w * 0.5, a + s.w * 0.5, f, f + 4.0, top - 6.0, top + 4.0, timber);
    if !near {
        b.mat = MAT_PLAIN;
        return;
    }
    // shutters beside the upper windows of the front, one of them gone
    b.mat = MAT_WOOD;
    let green = pal.hex(if pal.rich { 0x6c786a } else { 0x3f5a45 });
    let foot = s.level(1) + SILL;
    for (k, u) in [(0, 108.0), (1, 468.0)] {
        for side in [-1.0, 1.0] {
            if k == 1 && side > 0.0 && (!pal.rich || crate::upkeep::left(pal)) {
                continue;
            }
            let m = start + u + side * 48.0;
            fr.cuboid(b, m - 12.0, m + 12.0, f + 0.5, f + 3.0, foot - 2.0, foot + GLASS + 2.0, green);
        }
    }
    // a pair of old skis crossed on the gable
    b.mat = MAT_PLAIN;
    let ski = pal.hex(if pal.rich { 0x9c9074 } else { 0xd8c9a0 });
    for sg in [-1.0, 1.0] {
        let p = |u: f64, z: f64| fr.at(a + sg * u, f + 1.5 + 0.6 * sg, top + z);
        quad_pts(b, p(-34.0, 12.0), p(-29.0, 9.0), p(33.0, 52.0), p(28.0, 55.0), fr.at(a, f - 10.0, top + 30.0), ski);
    }
    // ТУРБАЗА: the climbers' lodge
    let word = [13, 20, 4, 15, 3, 16, 3];
    b.mat = MAT_WOOD;
    fr.cuboid(b, a - 66.0, a + 66.0, edge, edge + 3.0, floor - 6.0, floor + 24.0, timber);
    b.mat = MAT_PLAIN;
    if !pal.rich {
        crate::civic::letters(b, fr, &word, a, edge + 3.0, floor - 6.0, 4.2, 1.0, crate::civic::ivory(pal));
        return;
    }
    crate::oldtrade::worn_letters(b, fr, pal, s, &word, a, edge + 3.0, floor - 6.0, 4.2, timber);
    let w = crate::walls::Walls::of(fr, s);
    let slope = high / (s.w * 0.5);
    crate::oldtrade::gutters(b, fr, pal, s, top - slope * 16.0, 16.0);
    crate::oldtrade::meter(b, &w, pal, 0, start + 34.0, s.base + GROUND_UP + 38.0);
    crate::oldtrade::posters(b, &w, pal, s, 0, a + 40.0, s.base + GROUND_UP + 30.0);
    let was = crate::oldtrade::weather(b, MAT_SIDING, s.base);
    for (side, u, z) in [(1, a - 130.0, 30.0), (1, a + 150.0, 118.0)] {
        w.flat(b, side, [u - 34.0, u + 26.0], [s.base + z, s.base + z + 24.0], 0.5, pal.hex(0xb4ac9e));
        w.flat(b, side, [u - 18.0, u + 40.0], [s.base + z + 24.0, s.base + z + 36.0], 0.5, pal.hex(0x857a6a));
    }
    b.grain = was;
    b.mat = MAT_PLAIN;
}

// The balcony, over everybody's heads, its posts and the chimney.
pub fn collision(s: &HouseSpec, obs: &mut Vec<Obstacle>) {
    if !is(s.civic) {
        return;
    }
    let floor = s.level(1) + GROUND_UP;
    let mut add = |kind: u8, a: f64, f: f64, hu: f64, hv: f64, z0: f64, top: f64, over: bool| {
        let mut o = Obstacle::new(kind);
        let (x, y) = to_world(s, a, f);
        o.x = x;
        o.y = y;
        o.ux = -s.fy;
        o.uy = s.fx;
        o.hu = hu;
        o.hv = hv;
        o.z0 = z0;
        o.top = top;
        o.rooftop = over;
        (o.lot_x, o.lot_y) = (s.lcx, s.lcy);
        obs.push(o);
    };
    add(KIND_BOX, s.shift, s.front_b + BALCONY_OUT * 0.5, BALCONY_HALF, BALCONY_OUT * 0.5, floor - 8.0, floor + BALCONY_RAIL, true);
    for p in POSTS {
        add(KIND_STAND, s.shift + p, s.front_b + BALCONY_OUT - 7.0, 5.0, 5.0, s.base - 30.0, floor - 8.0, false);
    }
    let f = s.front_b - s.d + (HEARTH[2] + HEARTH[3]) * 0.5;
    add(KIND_BOX, s.shift - s.w * 0.5 + 30.0, f, 20.0, 28.0, s.top(), s.top() + rise(s) - 17.0, true);
}

pub fn room_colour(pal: &Pal, room: u8) -> Option<Color> {
    if room == HALL || room == LANDING || room == SKIS {
        Some(pal.hex(0xb08a5e))
    } else {
        None
    }
}
