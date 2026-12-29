// flats - the block of flats (docs/design/buildings.md): four storeys on a town's lot, a stair in the middle and a flat to each side of
// it on every storey, each a living room with a kitchen corner, a bedroom and a bathroom. Its plan, what of it is furnished, its shell
// and what of the shell stops. worldlib's civic.rs hands it on to here, as it does the shops (premises.rs).
//
// Places are units from the end at `a` = shift - w/2 and from the back wall, x and y; the flat at that end is the first, and the other is
// its mirror image in the walls (not always in what stands where). The plan is laid out by the lot's real width (512..800) and depth
// (360..620) on cells of about 14 units: room rectangles on whole cells and walls on half ones, as the planner's houses have them, so
// that worldgen's furnishing takes it. The flights of the stair are one above the other along the wall of the first flat: up towards the
// back, and back past them to the front, where the next one starts and the two doors are.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_ENAMEL};
use fang::color::Color;
use worldgen::civic::{BLOCK, FLATS, TOWER};
use survival::loot::searchable;
use worldgen::furnish::{floor_geo, front_of, furnish_round, rect, FloorGeo, Piece, Rect, BASIN, BATH, CHAIR, DESK, FLOOR_LAMP, MIRROR, PICTURE, PLANT, RUG, TABLE, TABLE_LAMP, TOILET};
use worldgen::hash::{hash2, mix};
use worldgen::houseplan::{Floor, HousePlan, Opening, Room, Stair, Wall, OPEN_BACK, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW, FORM_HALF, ROOM_BATHROOM, ROOM_BEDROOM, ROOM_KITCHEN, ROOM_LIVING};

use crate::civic::SERVICE;
use crate::gfx::Pal;
use crate::housewalk::{to_world, GROUND_UP};
use crate::obstacle::{Obstacle, KIND_BOX};
use crate::town::{rich_window, Frame, HouseSpec};

pub const STAIRWELL: u8 = SERVICE + FLATS; // the kind of the room with the stair; nothing stands in it
pub const FLAT_ROOMS: usize = 4; // of one flat: living room, kitchen corner, bedroom, bathroom, in this order after the stairwell

const CELL: f64 = 14.0;
const HALL_HALF: f64 = 73.0; // from the middle of the house to the middle of a wall of the stairwell
const STAIR_BACK: f64 = 72.0; // the way to the back door behind the stair, from the back wall
const STAIR_FOOT: f64 = 96.0; // its foot is as far forward as if it began here
const STAIR_WIDE: f64 = 95.0; // from the middle of the wall it runs along: two lanes
const DOOR_FRONT: f64 = 56.0; // the middle of a flat's door from the front of the house
const WINDOW_LOW: f64 = 44.0; // a window's sill above its storey's foot, and its height
const WINDOW_HIGH: f64 = 38.0;
const LIVING_HALF: f64 = 31.0; // half the width of a living room's window to the street
const BALCONY_HALF: f64 = 46.0;
const BALCONY_OUT: f64 = 24.0;
const BALCONY_RAIL: f64 = 28.0; // above the balcony's floor
const HUT_HIGH: f64 = 40.0;
const TABLE_CLEAR: f64 = 36.0; // round a kitchen's table: its chairs, and a body past them
const EMPTY_SHARE: u32 = 50; // of the flats have been cleared out, percent

pub fn is(civic: u8) -> bool {
    worldgen::civic::flats(civic)
}

// How many storeys: four, those of a large town three to five by their lot, and its towers seven.
fn storeys(s: &HouseSpec) -> i32 {
    if s.civic == TOWER {
        7
    } else if s.civic == BLOCK {
        let d = hash2(s.lcx.floor() as i32, s.lcy.floor() as i32, 911);
        if d < 0.25 { 3 } else if d < 0.7 { 4 } else { 5 }
    } else {
        4
    }
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    s.storeys = storeys(&s);
    s.pitched = false;
    s.ridge_lat = false;
    s
}

pub fn wall_colour(pal: &Pal, s: &HouseSpec) -> Color {
    if s.civic != FLATS {
        // more of them stand together in a large town, so there are more paints
        let tones: [u32; 8] = [0xc9c6bb, 0xd3c29a, 0xb7c2c6, 0xc7a58c, 0xd9d3c4, 0xa9b39a, 0xc9b48a, 0xb9a79c];
        let n = hash2(s.lcx.floor() as i32, s.lcy.floor() as i32, 912) * if s.civic == TOWER { 3.0 } else { 8.0 };
        return pal.hex(tones[(n as usize).min(7)]);
    }
    let tones: [u32; 3] = [0xc9c6bb, 0xd3c29a, 0xb7c2c6];
    pal.hex(tones[s.wi % 3])
}

// The plan's cells and where the walls stand, in cells.
#[derive(Clone, Copy)]
struct Layout {
    cw: i32,
    ch: i32,
    cx: f64, // a cell's width in units, and its depth
    cy: f64,
    hall: f64, // the stairwell's wall on the side of the first flat; the other is at cw - hall
    row: f64,  // the wall between a flat's front room and its back rooms
}

// The line of a wall that is nearest to `v` units: half a cell past a whole one.
fn line(v: f64, cell: f64) -> f64 {
    (v / cell - 0.5).round() + 0.5
}

fn layout(s: &HouseSpec) -> Layout {
    let cw = ((s.w / CELL) as i32) / 2 * 2;
    let ch = (s.d / CELL) as i32;
    let (cx, cy) = (s.w / cw as f64, s.d / ch as f64);
    let hall = line(s.w * 0.5 - HALL_HALF, cx);
    let row = line((s.d * 0.41).max(150.0).min(240.0), cy);
    Layout { cw: cw, ch: ch, cx: cx, cy: cy, hall: hall, row: row }
}

// Half the width of the stairwell, to the middles of its walls.
pub fn hall_half(s: &HouseSpec) -> f64 {
    let l = layout(s);
    s.w * 0.5 - l.hall * l.cx
}

// Which of its two forms a flat takes: is the bathroom at the end of the house and the kitchen with it (else both are beside the
// stairwell)? By the lot, storey and side.
fn bath_outside(s: &HouseSpec, k: usize, side: usize) -> bool {
    hash2(s.lcx.floor() as i32, s.lcy.floor() as i32, 900 + (k * 2 + side) as i32) < 0.5
}

// The plan being made of one storey. `side`: 0 the flat at x = 0, 1 the one at the other end, which mirrors it.
struct Make {
    l: Layout,
    w: f64,
    f: Floor,
}

impl Make {
    fn i(&self, side: usize, i: f64) -> f64 {
        if side == 0 {
            i
        } else {
            self.l.cw as f64 - i
        }
    }

    fn rect(&self, side: usize, i0: f64, j0: f64, i1: f64, j1: f64) -> [f64; 4] {
        let (a, b) = (self.i(side, i0), self.i(side, i1));
        [a.min(b), j0, a.max(b), j1]
    }

    // An opening in a wall along the front at row line `at` (its middle `mid` units from the first flat's end), or in one along an end at
    // column line `at` (`mid` units from the back).
    fn hole(&mut self, kind: u8, side: usize, along: bool, at: f64, mid: f64, half: f64, a: i32, b: i32) {
        let (at, mid, cell) = if along {
            (at, if side == 0 { mid } else { self.w - mid }, self.l.cx)
        } else {
            (self.i(side, at), mid, self.l.cy)
        };
        self.f.openings.push(Opening { kind: kind, along_i: along, at: at, from: (mid - half) / cell, to: (mid + half) / cell, a: a, b: b });
    }

    // The flat of one side of storey k. The front room has one door to the back rooms, into the bedroom, and the bathroom is off the
    // bedroom: the kitchen corner stands before the bathroom, and nothing has to be got past it.
    fn flat(&mut self, s: &HouseSpec, k: usize, side: usize) {
        let l = self.l;
        let ch = l.ch as f64;
        let hall = l.hall * l.cx; // the middle of the stairwell's wall
        let back = l.row * l.cy; // and of the wall behind the front room
        let wide = hall - 15.0; // clear
        let bath = (wide * 0.34).max(70.0).min(108.0);
        let outside = bath_outside(s, k, side);
        // the wall between bathroom and bedroom
        let split = line(if outside { 15.0 + bath } else { hall - 6.0 - bath }, l.cx);
        let sx = split * l.cx;
        let first = (1 + side * FLAT_ROOMS) as i32;
        let (living, bedroom, bathroom) = (first, first + 2, first + 3); // (first + 1 is the kitchen corner, which has no door)
        // the kitchen corner: in the front room, behind, at the bathroom's side
        let kw = (wide * 0.5).max(84.0).min(126.0);
        let kd = ((s.d - back - 15.0) * 0.5).max(84.0).min(112.0);
        let ki = ((if outside { 15.0 + kw } else { hall - 3.0 - kw }) / l.cx).round();
        let kj = ((back + 3.0 + kd) / l.cy).round();
        let j = l.row - 0.5;
        let (beside, corner) = if outside {
            (self.rect(side, ki, j, l.hall - 0.5, kj), self.rect(side, 0.0, j, ki, kj))
        } else {
            (self.rect(side, 0.0, j, ki, kj), self.rect(side, ki, j, l.hall - 0.5, kj))
        };
        let front = self.rect(side, 0.0, kj, l.hall - 0.5, ch);
        self.f.rooms.push(Room { kind: ROOM_LIVING, rects: vec![front, beside] });
        self.f.rooms.push(Room { kind: ROOM_KITCHEN, rects: vec![corner] });
        let (end, inner) = (self.rect(side, 0.0, 0.0, split - 0.5, j), self.rect(side, split - 0.5, 0.0, l.hall - 0.5, j));
        self.f.rooms.push(Room { kind: ROOM_BEDROOM, rects: vec![if outside { inner } else { end }] });
        self.f.rooms.push(Room { kind: ROOM_BATHROOM, rects: vec![if outside { end } else { inner }] });
        let at = self.i(side, split);
        self.f.walls.push(Wall { along_i: false, outer: false, at: at, from: 0.0, to: l.row });
        let (from, to) = (self.i(side, 0.0), self.i(side, l.hall));
        self.f.walls.push(Wall { along_i: true, outer: false, at: l.row, from: from.min(to), to: from.max(to) });
        // the door from the stairwell, the bedroom's beside the kitchen, and the bathroom's from the bedroom
        self.hole(OPEN_INNER, side, false, l.hall, s.d - DOOR_FRONT, 21.0, living, 0);
        let kx = ki * l.cx;
        let door = if outside { sx.max(kx) + 27.0 } else { sx.min(kx) - 27.0 };
        self.hole(OPEN_INNER, side, true, l.row, door, 21.0, bedroom, living);
        self.hole(OPEN_INNER, side, false, split, back - 34.0, 21.0, bathroom, bedroom);
        // to the street: one window with the balcony, and a second where the flat is wide
        if wide < 230.0 {
            self.hole(OPEN_WINDOW, side, true, ch, 12.0 + wide * 0.5, LIVING_HALF, living, -1);
        } else {
            self.hole(OPEN_WINDOW, side, true, ch, 12.0 + wide * 0.3, LIVING_HALF, living, -1);
            self.hole(OPEN_WINDOW, side, true, ch, 12.0 + wide * 0.76, LIVING_HALF, living, -1);
        }
        // the end of the house
        let mid = (back + s.d - 12.0) * 0.5;
        self.hole(OPEN_WINDOW, side, false, 0.0, if outside { mid.max(kj * l.cy + 30.0) } else { mid }, 26.0, living, -1);
        if !outside {
            self.hole(OPEN_WINDOW, side, false, 0.0, back * 0.5, 22.0, bedroom, -1);
        }
        // and the back
        let (end_mid, inner_mid) = ((12.0 + sx - 3.0) * 0.5, (sx + 3.0 + hall - 3.0) * 0.5);
        let (at_end, at_inner) = if outside { (bathroom, bedroom) } else { (bedroom, bathroom) };
        self.hole(OPEN_WINDOW, side, true, 0.0, end_mid, if outside { 14.0 } else { 24.0 }, at_end, -1);
        self.hole(OPEN_WINDOW, side, true, 0.0, inner_mid, if outside { 24.0 } else { 14.0 }, at_inner, -1);
    }
}

pub fn plan(s: &HouseSpec) -> HousePlan {
    let l = layout(s);
    let (cw, ch) = (l.cw as f64, l.ch as f64);
    let mut floors = Vec::new();
    for k in 0..s.storeys as usize {
        let mut m = Make { l: l, w: s.w, f: Floor { rooms: Vec::new(), walls: Vec::new(), openings: Vec::new(), stairs: Vec::new() } };
        m.f.rooms.push(Room { kind: STAIRWELL, rects: vec![[l.hall - 0.5, 0.0, cw - l.hall - 0.5, ch]] });
        for at in [l.hall, cw - l.hall] {
            m.f.walls.push(Wall { along_i: false, outer: false, at: at, from: 0.0, to: ch });
        }
        // the stair: up along the first flat's wall to a landing, and back beside it
        if k + 1 < s.storeys as usize {
            let run = (s.d * 0.4).max(144.0).min(176.0);
            m.f.stairs.push(Stair { rect: [l.hall, STAIR_BACK / l.cy, l.hall + STAIR_WIDE / l.cx, (STAIR_FOOT + run) / l.cy], up: 0, form: FORM_HALF });
        }
        let mid = s.w * 0.5;
        if k == 0 {
            m.hole(OPEN_FRONT, 0, true, ch, mid, 21.0, 0, -1);
            m.hole(OPEN_BACK, 0, true, 0.0, mid, 21.0, 0, -1);
        } else {
            m.hole(OPEN_WINDOW, 0, true, 0.0, mid, 24.0, 0, -1);
        }
        m.flat(s, k, 0);
        m.flat(s, k, 1);
        floors.push(m.f);
    }
    HousePlan { cw: l.cw, ch: l.ch, floors: floors }
}

// What is left out of a flat's furniture, so that eight flats stay within what a chunk can be made of: the small things that hold
// nothing.
fn trimmed(kind: u8) -> bool {
    kind == RUG || kind == PICTURE || kind == PLANT || kind == MIRROR || kind == TABLE_LAMP || kind == FLOOR_LAMP
}

// The way from the bedroom's door past the kitchen corner into the front room: nothing stands in it. (The living room and the kitchen
// are furnished apart, and neither sees what the other has put at the line between them.)
fn passage(plan: &HousePlan, s: &HouseSpec, floor: usize, flat: usize) -> Rect {
    let (cx, cy) = (s.w / plan.cw as f64, s.d / plan.ch as f64);
    let bedroom = (1 + flat * FLAT_ROOMS + 2) as i32;
    let kitchen = &plan.floors[floor].rooms[1 + flat * FLAT_ROOMS + 1];
    let below = (kitchen.rects[0][3] + 0.5) * cy + 40.0;
    for o in plan.floors[floor].openings.iter() {
        if o.kind == OPEN_INNER && o.along_i && o.a == bedroom {
            return rect(o.from * cx - 2.0, o.at * cy, o.to * cx + 2.0, below);
        }
    }
    rect(0.0, 0.0, 0.0, 0.0)
}

// What makes a bathroom one.
fn fixture(kind: u8) -> bool {
    kind == TOILET || kind == BATH || kind == BASIN
}

// Can a body stand before this piece? (A nightstand between a bed and a wall cannot be got at. The chair at a desk is no hindrance.)
fn faced(g: &FloorGeo, p: &Piece, others: &[Piece], floor: usize) -> bool {
    let r = p.rect();
    let (dx, dy) = front_of(p.turn);
    let half = if dx != 0.0 { r.x1 - r.x0 } else { r.y1 - r.y0 } * 0.5;
    let (x, y) = ((r.x0 + r.x1) * 0.5 + dx * (half + 16.0), (r.y0 + r.y1) * 0.5 + dy * (half + 16.0));
    let near = |r: &Rect| {
        let (ex, ey) = ((r.x0 - x).max(x - r.x1).max(0.0), (r.y0 - y).max(y - r.y1).max(0.0));
        ex * ex + ey * ey < 14.0 * 14.0
    };
    !g.walls.iter().any(|w| near(&w.r)) && !others.iter().any(|q| q.floor == floor && q.blocks && q.kind != CHAIR && !(q.x == p.x && q.y == p.y) && near(&q.rect()))
}

pub fn furnish(plan: &HousePlan, s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    if room == 0 {
        return;
    }
    let mut all: Vec<Piece> = Vec::new();
    let part = (room - 1) % FLAT_ROOMS; // 0 the living room, 1 the kitchen
    let way = passage(plan, s, floor, (room - 1) / FLAT_ROOMS);
    furnish_round(plan, s.w, s.d, seed, floor, room, &(if part < 2 { vec![way] } else { Vec::new() }), s.civic != FLATS, &mut all);
    let g = floor_geo(plan, s.w, s.d, floor);
    let mut kept: Vec<Piece> = Vec::new();
    for n in 0..all.len() {
        let p = all[n];
        // (a flat eats in its kitchen: a second table in the front room would be in the way of it)
        let at_desk = all.iter().any(|q| q.kind == DESK && q.rect().grown(12.0).hits(&p.rect()));
        let dining = part == 0 && (p.kind == TABLE || (p.kind == CHAIR && !at_desk));
        if !trimmed(p.kind) && !dining && !(part < 2 && p.blocks && p.rect().grown(if p.kind == TABLE { TABLE_CLEAR } else { 0.0 }).hits(&way)) {
            kept.push(p);
        }
    }
    // the table stays if a body gets past it and its chairs to everything round them; chairs go with it
    let mut table = false;
    for n in (0..kept.len()).rev() {
        if kept[n].kind == TABLE {
            let room = kept[n].rect().grown(TABLE_CLEAR);
            let crowds = |q: &Piece| q.floor == floor && q.blocks && q.kind != CHAIR && q.kind != TABLE && q.rect().hits(&room);
            if kept.iter().any(|q| crowds(q)) || out.iter().any(|q| crowds(q)) {
                kept.remove(n);
            } else {
                table = true;
            }
        }
    }
    for n in 0..kept.len() {
        let p = kept[n];
        if part == 1 && p.kind == CHAIR && !table {
            continue;
        }
        // (nor does a chair stay without its desk)
        if part != 1 && p.kind == CHAIR && !out.iter().any(|q| q.floor == floor && q.kind == DESK && q.rect().grown(12.0).hits(&p.rect())) {
            continue;
        }
        // (a table is got at from any side; and a bathroom is one with its toilet, bath and basin, however narrow: the furnishing has left a way to each)
        if p.kind == TABLE || fixture(p.kind) || !searchable(p.kind) || (faced(&g, &p, &kept, floor) && faced(&g, &p, out, floor)) {
            out.push(p);
        }
    }
}

// Has this room's flat been cleared out? A block has eight flats: were each as well stocked as a house, it would be a jackpot.
pub fn cleared(house: u32, floor: usize, room: usize) -> bool {
    room > 0 && mix(mix(house, 0x464c4154), (floor * 2 + (room - 1) / FLAT_ROOMS) as u32) % 100 < EMPTY_SHARE
}

// The living rooms' windows to the street on the upper storeys, each with a balcony before the first of its flat: the storey, the side
// and the window's middle across the front.
pub fn balconies(s: &HouseSpec) -> Vec<(usize, usize, f64)> {
    let l = layout(s);
    let wide = l.hall * l.cx - 15.0;
    let mid = 12.0 + wide * if wide < 230.0 { 0.5 } else { 0.3 };
    let a0 = s.shift - s.w * 0.5;
    let mut out = Vec::new();
    for k in 1..s.storeys as usize {
        out.push((k, 0, a0 + mid));
        out.push((k, 1, a0 + s.w - mid));
    }
    out
}

// The house number on the plate by the door.
pub fn number(s: &HouseSpec) -> u32 {
    1 + mix(s.lcx.floor() as i32 as u32, s.lcy.floor() as i32 as u32) % 97
}

// The roof's stair hut: from `a` - half to `a` + half, from f0 to f1.
fn hut(s: &HouseSpec) -> (f64, f64, f64, f64) {
    let back = s.front_b - s.d;
    (s.shift, 48.0, back + 40.0, back + 130.0)
}

// What of the block stands out over somebody's head: the balconies, the roof over the front door and the hut on the roof. Walkers and
// cars go under; the camera, aircraft and shots do not go through.
pub fn collision(s: &HouseSpec, obs: &mut Vec<Obstacle>) {
    if !is(s.civic) {
        return;
    }
    let mut add = |a: f64, f0: f64, f1: f64, half: f64, z0: f64, top: f64| {
        let mut o = Obstacle::new(KIND_BOX);
        let (x, y) = to_world(s, a, (f0 + f1) * 0.5);
        o.x = x;
        o.y = y;
        o.ux = -s.fy;
        o.uy = s.fx;
        o.hu = half;
        o.hv = (f1 - f0) * 0.5;
        o.z0 = z0;
        o.top = top;
        o.rooftop = true;
        (o.lot_x, o.lot_y) = (s.lcx, s.lcy); // (whose it is: the editor takes a balcony for its block)
        obs.push(o);
    };
    for (k, _side, a) in balconies(s) {
        let floor = s.level(k as i32) + GROUND_UP;
        add(a, s.front_b, s.front_b + BALCONY_OUT, BALCONY_HALF, floor - 6.0, floor + BALCONY_RAIL);
    }
    let sill = s.base + GROUND_UP;
    add(s.shift, s.front_b, s.front_b + 40.0, 46.0, sill + 82.0, sill + 88.0);
    let (a, half, f0, f1) = hut(s);
    add(a, f0, f1, half, s.top(), s.top() + HUT_HIGH);
}

// Digits, five rows each, three dots wide, on a face to the front at `f`: their middle at `a`, their foot at `z`, a dot `step` wide.
fn digits(b: &mut Batch, fr: &Frame, pal: &Pal, n: u32, a: f64, f: f64, z: f64, step: f64) {
    const ROWS: [[u8; 5]; 10] = [[7, 5, 5, 5, 7], [2, 6, 2, 2, 7], [7, 1, 7, 4, 7], [7, 1, 7, 1, 7], [5, 5, 7, 1, 1], [7, 4, 7, 1, 7], [7, 4, 7, 5, 7], [7, 1, 1, 1, 1], [7, 5, 7, 5, 7], [7, 5, 7, 1, 7]];
    let count = if n >= 10 { 2 } else { 1 };
    // (seen from the front, positive a is to the left)
    let mut left = a + (count as f64 * 4.0 - 1.0) * step * 0.5;
    for k in 0..count {
        let d = if count == 2 && k == 0 { n / 10 } else { n % 10 } as usize;
        for row in 0..5 {
            for col in 0..3 {
                if ROWS[d][row] & (4 >> col) == 0 {
                    continue;
                }
                let u = left - (col as f64 + 1.0) * step;
                let y = z + (4 - row) as f64 * step;
                fr.cuboid(b, u, u + step, f - 0.5, f + 0.6, y, y + step, pal.hex(0xf2efe2));
            }
        }
        left -= 4.0 * step;
    }
}

// What the closed block and the open one both have: the flat roof with its parapet, hut and aerials, the panel joints, the raised bay of
// the stair with the roof over its door and the house number, and the balconies.
pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let wall = wall_colour(pal, s);
    let joint = wall.scaled(0.72);
    let bay = wall.scaled(0.86);
    let dark = pal.hex(0x343d40);
    let a = s.shift;
    let f = s.front_b;
    let w = s.w * 0.5;
    let back = f - s.d;
    let roof = s.top();
    let sill = s.base + GROUND_UP;
    let hall = hall_half(s);
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, a - w, a + w, back, f, roof, roof + 4.0, pal.roofs[s.ri]); // (the stand-in's roof is one of these)
    let (out, t, high) = (3.0, 8.0, 12.0);
    for edge in [[a - w - out, a + w + out, f - t, f + out], [a - w - out, a + w + out, back - out, back + t], [a - w - out, a - w + t, back + t, f - t], [a + w - t, a + w + out, back + t, f - t]] {
        fr.cuboid(b, edge[0], edge[1], edge[2], edge[3], roof - 2.0, roof + high, joint);
    }
    // the stair's bay: proud of the front, beside the door below and over it above
    for side in [-1.0, 1.0] {
        let (u0, u1) = (a + side * 30.0, a + side * hall);
        fr.cuboid(b, u0.min(u1), u0.max(u1), f - 1.0, f + 3.0, s.base + 6.0, sill + 88.0, bay);
    }
    fr.cuboid(b, a - hall, a + hall, f - 1.0, f + 3.0, sill + 88.0, roof - 2.0, bay); // (up to the parapet, which is as far out)
    // the roof over the door (housewalk.rs, add_steps, stops the camera under it)
    fr.cuboid(b, a - 46.0, a + 46.0, f - 0.4, f + 40.0, sill + 82.0, sill + 88.0, joint);
    b.mat = MAT_ENAMEL;
    fr.cuboid(b, a - 16.0, a + 16.0, f + 3.0, f + 4.5, sill + 92.0, sill + 112.0, pal.hex(0x244675));
    if near {
        b.mat = MAT_PLAIN;
        digits(b, fr, pal, number(s), a, f + 4.6, sill + 95.0, 2.8);
        // the joints between the panels: at every floor, and up the walls where no window is
        b.mat = MAT_CONCRETE;
        for k in 1..s.storeys {
            let z = s.level(k) + GROUND_UP - 4.0;
            for side in [-1.0, 1.0] {
                let (u0, u1) = (a + side * hall, a + side * (w + 1.0));
                fr.cuboid(b, u0.min(u1), u0.max(u1), f - 0.5, f + 1.0, z, z + 1.6, joint);
                let x = a + side * w;
                fr.cuboid(b, x - 1.0, x + 1.0, back, f, z, z + 1.6, joint);
            }
            fr.cuboid(b, a - w - 1.0, a + w + 1.0, back - 1.0, back + 0.5, z, z + 1.6, joint);
        }
        let l = layout(s);
        for side in [-1.0, 1.0] {
            let x = a + side * w;
            let v = back + l.row * l.cy;
            fr.cuboid(b, x - 1.0, x + 1.0, v - 0.8, v + 0.8, s.base + 4.0, roof - 2.0, joint);
            for u in [a + side * (w - 1.0), a + side * hall] {
                fr.cuboid(b, u - 0.8, u + 0.8, back - 1.0, back + 0.5, s.base + 4.0, roof - 2.0, joint);
            }
            fr.cuboid(b, x - 1.0, x + 1.0, f - 0.5, f + 1.0, s.base + 4.0, roof - 2.0, joint);
        }
    }
    // the balconies, each flat's panel in a colour of its own
    b.mat = MAT_CONCRETE;
    let paints: [u32; 3] = [0x8d9a8c, 0xa9745a, 0x7f8fa3];
    for (k, side, u) in balconies(s) {
        let floor = s.level(k as i32) + GROUND_UP;
        let col = pal.hex(paints[(mix(number(s), (k * 2 + side) as u32) % 3) as usize]);
        let (u0, u1, end) = (u - BALCONY_HALF, u + BALCONY_HALF, f + BALCONY_OUT);
        fr.cuboid(b, u0, u1, f - 1.0, end, floor - 6.0, floor, joint);
        fr.cuboid(b, u0, u1, end - 2.0, end, floor, floor + BALCONY_RAIL - 2.0, col);
        for q in [u0, u1 - 2.0] {
            fr.cuboid(b, q, q + 2.0, f - 1.0, end - 2.0, floor, floor + BALCONY_RAIL - 2.0, col);
        }
        if near {
            fr.cuboid(b, u0 - 0.5, u1 + 0.5, end - 3.0, end + 0.5, floor + BALCONY_RAIL - 2.0, floor + BALCONY_RAIL, dark);
        }
    }
    let (ha, half, f0, f1) = hut(s);
    fr.cuboid(b, ha - half, ha + half, f0, f1, roof, roof + HUT_HIGH - 2.0, wall); // (its top is inside the slab over it)
    fr.cuboid(b, ha - half - 4.0, ha + half + 4.0, f0 - 4.0, f1 + 4.0, roof + HUT_HIGH - 4.0, roof + HUT_HIGH, joint);
    b.mat = MAT_PLAIN;
    fr.cuboid(b, ha - 14.0, ha + 14.0, f1 - 0.5, f1 + 1.5, roof + 4.0, roof + 32.0, dark);
    // aerials
    let count = 2 + (number(s) % 3) as i32;
    for i in 0..count {
        let u = a - w + s.w * (i as f64 + 0.6) / (count as f64 + 0.3);
        let v = back + s.d * if i % 2 == 0 { 0.62 } else { 0.42 };
        let top = roof + 46.0 + (mix(number(s), i as u32) % 24) as f64;
        fr.cuboid(b, u - 1.0, u + 1.0, v - 1.0, v + 1.0, roof + 4.0, top, dark);
        if near {
            for bar in 0..3 {
                let y = top - 3.0 - bar as f64 * 7.0;
                let reach = 9.0 + bar as f64 * 3.0;
                fr.cuboid(b, u - reach, u + reach, v - 0.6, v + 0.6, y, y + 1.2, dark);
            }
        }
    }
}

// The doors and windows of the closed block, where the open one has its holes.
pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    let p = plan(s);
    for k in 0..p.floors.len() {
        let holes = &p.floors[k].openings;
        for n in 0..holes.len() {
            let o = holes[n];
            if o.kind == OPEN_INNER {
                continue;
            }
            let (side, start, scale) = if o.along_i {
                (if o.at == 0.0 { 1 } else { 0 }, s.shift - s.w * 0.5, s.w / p.cw as f64)
            } else {
                (if o.at == 0.0 { 3 } else { 2 }, s.front_b - s.d, s.d / p.ch as f64)
            };
            let u = start + (o.from + o.to) * scale * 0.5;
            if o.kind == OPEN_WINDOW {
                rich_window(b, fr, pal, s, side, u, s.level(k as i32) + WINDOW_LOW, (o.to - o.from) * scale * 0.5, WINDOW_HIGH, near);
            } else {
                crate::premises::closed_door(b, fr, pal, s, o.kind, u, near, ajar);
            }
        }
    }
    b.mat = MAT_PLAIN;
}

// The paint of the stairwell's walls (a flat's rooms have a home's).
pub fn room_colour(pal: &Pal, room: u8) -> Option<Color> {
    if room == STAIRWELL {
        Some(pal.hex(0xb4c4ae))
    } else {
        None
    }
}
