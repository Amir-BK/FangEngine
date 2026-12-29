// wharf - the houses of the places an island has one of (worldgen::places, docs/design/landmarks.md): the transmitter hall, the port's, the
// fishermen's sheds and the ferry's terminals. Every rule about a kind of house (civic.rs, town.rs, housewalk.rs, interior.rs, ...) asks here, and
// here each is handed to the file it is made in: transmitter.rs, portside.rs, ship.rs, lighthouse.rs, sheds.rs, terminal.rs, bunker.rs, church.rs (the towns'
// own, docs/design/church.md), which all have the same functions. What
// those files share is below: the maker of a plan, the closed house read off its plan, and a plain hall.

use fang::batch::Batch;
use fang::color::Color;
use survival::item::ItemId;
use worldgen::furnish::{Piece, COUNTER, OF_SEED, WARDROBE};
use worldgen::hash::mix;
use worldgen::houseplan::{Floor, HousePlan, Opening, Room, Stair, Wall, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW};

use crate::gfx::Pal;
use crate::housewalk::{Block, HouseWalk};
use crate::obstacle::Obstacle;
use crate::town::{rich_window, Frame, HouseSpec};
use crate::{bunker, church, church_looks, lighthouse, portside, sheds, ship, terminal, transmitter};

pub fn is(civic: u8) -> bool {
    transmitter::is(civic) || portside::is(civic) || ship::is(civic) || lighthouse::is(civic) || sheds::is(civic) || terminal::is(civic) || bunker::is(civic) || church::is(civic)
}

// Storeys, roof and looks (town.rs's HouseSpec), from the lot's own.
pub fn spec(s: HouseSpec) -> HouseSpec {
    if transmitter::is(s.civic) {
        transmitter::spec(s)
    } else if portside::is(s.civic) {
        portside::spec(s)
    } else if ship::is(s.civic) {
        ship::spec(s)
    } else if lighthouse::is(s.civic) {
        lighthouse::spec(s)
    } else if sheds::is(s.civic) {
        sheds::spec(s)
    } else if terminal::is(s.civic) {
        terminal::spec(s)
    } else if church::is(s.civic) {
        church::spec(s)
    } else if bunker::is(s.civic) {
        bunker::spec(s)
    } else {
        s
    }
}

// From one floor to the next; none: a home's.
pub fn storey(civic: u8) -> Option<f64> {
    if transmitter::is(civic) {
        transmitter::storey(civic)
    } else if portside::is(civic) {
        portside::storey(civic)
    } else if ship::is(civic) {
        ship::storey(civic)
    } else if lighthouse::is(civic) {
        lighthouse::storey(civic)
    } else if sheds::is(civic) {
        sheds::storey(civic)
    } else if terminal::is(civic) {
        terminal::storey(civic)
    } else if church::is(civic) {
        church::storey(civic)
    } else if bunker::is(civic) {
        bunker::storey(civic)
    } else {
        None
    }
}

pub fn wall_colour(pal: &Pal, s: &HouseSpec) -> Color {
    if transmitter::is(s.civic) {
        transmitter::wall_colour(pal, s)
    } else if portside::is(s.civic) {
        portside::wall_colour(pal, s)
    } else if ship::is(s.civic) {
        ship::wall_colour(pal, s)
    } else if lighthouse::is(s.civic) {
        lighthouse::wall_colour(pal, s)
    } else if sheds::is(s.civic) {
        sheds::wall_colour(pal, s)
    } else if terminal::is(s.civic) {
        terminal::wall_colour(pal, s)
    } else if church::is(s.civic) {
        church::wall_colour(pal, s)
    } else if bunker::is(s.civic) {
        bunker::wall_colour(pal, s)
    } else {
        pal.walls[s.wi]
    }
}

// A MAT_ of fang::batch.
pub fn wall_material(s: &HouseSpec) -> u8 {
    if transmitter::is(s.civic) {
        transmitter::wall_material(s)
    } else if portside::is(s.civic) {
        portside::wall_material(s)
    } else if ship::is(s.civic) {
        ship::wall_material(s)
    } else if lighthouse::is(s.civic) {
        lighthouse::wall_material(s)
    } else if sheds::is(s.civic) {
        sheds::wall_material(s)
    } else if terminal::is(s.civic) {
        terminal::wall_material(s)
    } else if church::is(s.civic) {
        church::wall_material(s)
    } else if bunker::is(s.civic) {
        bunker::wall_material(s)
    } else {
        crate::mats::MAT_PLASTER
    }
}

// How far a pitched roof's ridge is above the walls; none: as a house's.
pub fn rise(s: &HouseSpec) -> Option<f64> {
    if transmitter::is(s.civic) {
        transmitter::rise(s)
    } else if portside::is(s.civic) {
        portside::rise(s)
    } else if ship::is(s.civic) {
        ship::rise(s)
    } else if lighthouse::is(s.civic) {
        lighthouse::rise(s)
    } else if sheds::is(s.civic) {
        sheds::rise(s)
    } else if terminal::is(s.civic) {
        terminal::rise(s)
    } else if church::is(s.civic) {
        church::rise(s)
    } else if bunker::is(s.civic) {
        bunker::rise(s)
    } else {
        None
    }
}

pub fn plan(s: &HouseSpec) -> HousePlan {
    if transmitter::is(s.civic) {
        transmitter::plan(s)
    } else if portside::is(s.civic) {
        portside::plan(s)
    } else if ship::is(s.civic) {
        ship::plan(s)
    } else if lighthouse::is(s.civic) {
        lighthouse::plan(s)
    } else if sheds::is(s.civic) {
        sheds::plan(s)
    } else if terminal::is(s.civic) {
        terminal::plan(s)
    } else if church::is(s.civic) {
        church::plan(s)
    } else if bunker::is(s.civic) {
        bunker::plan(s)
    } else {
        hall(s, crate::civic::SERVICE + s.civic)
    }
}

pub fn furnish(plan: &HousePlan, s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    if transmitter::is(s.civic) {
        transmitter::furnish(plan, s, seed, floor, room, out);
    } else if portside::is(s.civic) {
        portside::furnish(plan, s, seed, floor, room, out);
    } else if ship::is(s.civic) {
        ship::furnish(plan, s, seed, floor, room, out);
    } else if lighthouse::is(s.civic) {
        lighthouse::furnish(plan, s, seed, floor, room, out);
    } else if sheds::is(s.civic) {
        sheds::furnish(plan, s, seed, floor, room, out);
    } else if terminal::is(s.civic) {
        terminal::furnish(plan, s, seed, floor, room, out);
    } else if church::is(s.civic) {
        church::furnish(plan, s, seed, floor, room, out);
    } else if bunker::is(s.civic) {
        bunker::furnish(plan, s, seed, floor, room, out);
    }
}

// What stands in the open house and stops people, besides its furniture.
pub fn fit(h: &mut HouseWalk) {
    if transmitter::is(h.spec.civic) {
        transmitter::fit(h);
    } else if portside::is(h.spec.civic) {
        portside::fit(h);
    } else if ship::is(h.spec.civic) {
        ship::fit(h);
    } else if lighthouse::is(h.spec.civic) {
        lighthouse::fit(h);
    } else if sheds::is(h.spec.civic) {
        sheds::fit(h);
    } else if terminal::is(h.spec.civic) {
        terminal::fit(h);
    } else if church::is(h.spec.civic) {
        church::fit(h);
    } else if bunker::is(h.spec.civic) {
        bunker::fit(h);
    }
}

// What is drawn in the open house besides its walls and furniture.
pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    if transmitter::is(s.civic) {
        transmitter::inside(b, fr, pal, s);
    } else if portside::is(s.civic) {
        portside::inside(b, fr, pal, s);
    } else if ship::is(s.civic) {
        ship::inside(b, fr, pal, s);
    } else if lighthouse::is(s.civic) {
        lighthouse::inside(b, fr, pal, s);
    } else if sheds::is(s.civic) {
        sheds::inside(b, fr, pal, s);
    } else if terminal::is(s.civic) {
        terminal::inside(b, fr, pal, s);
    } else if church::is(s.civic) {
        church_looks::inside(b, fr, pal, s);
    } else if bunker::is(s.civic) {
        bunker::inside(b, fr, pal, s);
    }
}

// The doors and windows of the closed house.
pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    if transmitter::is(s.civic) {
        transmitter::closed(b, fr, pal, s, near, ajar);
    } else if portside::is(s.civic) {
        portside::closed(b, fr, pal, s, near, ajar);
    } else if ship::is(s.civic) {
        ship::closed(b, fr, pal, s, near, ajar);
    } else if lighthouse::is(s.civic) {
        lighthouse::closed(b, fr, pal, s, near, ajar);
    } else if sheds::is(s.civic) {
        sheds::closed(b, fr, pal, s, near, ajar);
    } else if terminal::is(s.civic) {
        terminal::closed(b, fr, pal, s, near, ajar);
    } else if church::is(s.civic) {
        church_looks::closed(b, fr, pal, s, near, ajar);
    } else if bunker::is(s.civic) {
        bunker::closed(b, fr, pal, s, near, ajar);
    }
}

// What the closed house and the open one both have outside: the roof, and what is on the walls.
pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    if transmitter::is(s.civic) {
        transmitter::exterior(b, fr, pal, s, near);
    } else if portside::is(s.civic) {
        portside::exterior(b, fr, pal, s, near);
    } else if ship::is(s.civic) {
        ship::exterior(b, fr, pal, s, near);
    } else if lighthouse::is(s.civic) {
        lighthouse::exterior(b, fr, pal, s, near);
    } else if sheds::is(s.civic) {
        sheds::exterior(b, fr, pal, s, near);
    } else if terminal::is(s.civic) {
        terminal::exterior(b, fr, pal, s, near);
    } else if church::is(s.civic) {
        church_looks::exterior(b, fr, pal, s, near);
    } else if bunker::is(s.civic) {
        bunker::exterior(b, fr, pal, s, near);
    }
}

// What stops people outside, besides the walls.
pub fn collision(s: &HouseSpec, obs: &mut Vec<Obstacle>) {
    if transmitter::is(s.civic) {
        transmitter::collision(s, obs);
    } else if portside::is(s.civic) {
        portside::collision(s, obs);
    } else if ship::is(s.civic) {
        ship::collision(s, obs);
    } else if lighthouse::is(s.civic) {
        lighthouse::collision(s, obs);
    } else if sheds::is(s.civic) {
        sheds::collision(s, obs);
    } else if terminal::is(s.civic) {
        terminal::collision(s, obs);
    } else if church::is(s.civic) {
        church::collision(s, obs);
        crate::churchyard::collision(s, obs);
    }
}

pub fn room_colour(pal: &Pal, room: u8) -> Option<Color> {
    transmitter::room_colour(pal, room).or(portside::room_colour(pal, room)).or(ship::room_colour(pal, room)).or(lighthouse::room_colour(pal, room)).or(sheds::room_colour(pal, room)).or(terminal::room_colour(pal, room)).or(bunker::room_colour(pal, room)).or(church::room_colour(pal, room))
}

// What is found in a kind of room: at least so many things, up to so many more less one, each one of these.
pub fn supplies(room: u8) -> Option<(u32, u32, &'static [ItemId])> {
    transmitter::supplies(room).or(portside::supplies(room)).or(ship::supplies(room)).or(lighthouse::supplies(room)).or(sheds::supplies(room)).or(terminal::supplies(room)).or(bunker::supplies(room)).or(church::supplies(room))
}

// ---------------------------------------------------------------- for the files above

// A storey's plan in the making. Places along the walls are in units, everything else in cells of 16 units (a wall on a half one).
pub struct Make {
    pub f: Floor,
}

pub const CELL: f64 = 16.0;

impl Make {
    pub fn new() -> Make {
        Make { f: Floor { rooms: Vec::new(), walls: Vec::new(), openings: Vec::new(), stairs: Vec::new() } }
    }

    pub fn room(&mut self, kind: u8, rects: Vec<[f64; 4]>) {
        self.f.rooms.push(Room { kind: kind, rects: rects });
    }

    // An inner wall at `at`, along the front or away from it.
    pub fn wall(&mut self, along: bool, at: f64, from: f64, to: f64) {
        self.f.walls.push(Wall { along_i: along, outer: false, at: at, from: from, to: to });
    }

    // A door or window: its middle and half its width in units along the wall at `at`; between rooms `a` and `b` (-1: outside).
    pub fn hole(&mut self, kind: u8, along: bool, at: f64, mid: f64, half: f64, a: i32, b: i32) {
        self.f.openings.push(Opening { kind: kind, along_i: along, at: at, from: (mid - half) / CELL, to: (mid + half) / CELL, a: a, b: b });
    }

    pub fn stair(&mut self, rect: [f64; 4], up: u8, form: u8) {
        self.f.stairs.push(Stair { rect: rect, up: up, form: form });
    }
}

// The cells of a house: its width and depth have to be whole ones.
pub fn cells(s: &HouseSpec) -> (i32, i32) {
    ((s.w / CELL).round() as i32, (s.d / CELL).round() as i32)
}

// One room, the door in the middle of the front, a window to each side of it.
pub fn hall(s: &HouseSpec, kind: u8) -> HousePlan {
    let (cw, ch) = cells(s);
    let mut m = Make::new();
    m.room(kind, vec![[0.0, 0.0, cw as f64, ch as f64]]);
    m.hole(OPEN_FRONT, true, ch as f64, s.w * 0.5, 21.0, 0, -1);
    if s.w > 200.0 {
        m.hole(OPEN_WINDOW, true, ch as f64, s.w * 0.22, 24.0, 0, -1);
        m.hole(OPEN_WINDOW, true, ch as f64, s.w * 0.78, 24.0, 0, -1);
    }
    HousePlan { cw: cw, ch: ch, floors: vec![m.f] }
}

// A piece of furniture: its middle from the back wall's left end (seen from inside, facing the front), its size before it is turned.
pub fn piece(seed: u32, floor: usize, room: usize, kind: u8, x: f64, y: f64, size: [f64; 3], turn: u8, out: &mut Vec<Piece>) {
    let (hx, hy) = if turn % 2 == 0 { (size[0] * 0.5, size[1] * 0.5) } else { (size[1] * 0.5, size[0] * 0.5) };
    let tint = mix(seed, out.len() as u32);
    out.push(Piece { kind: kind, floor: floor, room: room, x: x, y: y, hx: hx, hy: hy, base: 0.0, height: size[2], turn: turn, blocks: true, house: seed, tint: tint, state: OF_SEED });
}

// Two lockers and a bench along the back wall of a plain hall.
pub fn furnish_hall(s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    let back = crate::housewalk::OUTER_T + 12.0;
    piece(seed, floor, room, WARDROBE, s.w * 0.5 - 60.0, back, [38.0, 20.0, 62.0], 0, out);
    piece(seed, floor, room, WARDROBE, s.w * 0.5 - 20.0, back, [38.0, 20.0, 62.0], 0, out);
    piece(seed, floor, room, COUNTER, s.w * 0.5 + 50.0, back + 2.0, [90.0, 26.0, 27.0], 0, out);
}

// A block of the plan's x and y (as `piece` has them) in the house's frame.
pub fn block(s: &HouseSpec, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> Block {
    let (a, f) = (s.shift - s.w * 0.5, s.front_b - s.d);
    Block::new(a + x0, a + x1, f + y0, f + y1, z0, z1)
}

// The closed house's doors and windows, read off its plan: windows from `sill` above the floor, `glass` high.
pub(crate) fn closed_as(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, p: &HousePlan, sill: f64, glass: f64, near: bool, ajar: bool) {
    for k in 0..p.floors.len() {
        for o in p.floors[k].openings.iter() {
            if o.kind == OPEN_INNER {
                continue;
            }
            let (side, start) = if o.along_i { (if o.at == 0.0 { 1 } else { 0 }, s.shift - s.w * 0.5) } else { (if o.at == 0.0 { 3 } else { 2 }, s.front_b - s.d) };
            let u = start + (o.from + o.to) * CELL * 0.5;
            if o.kind == OPEN_WINDOW {
                rich_window(b, fr, pal, s, side, u, s.level(k as i32) + sill, (o.to - o.from) * CELL * 0.5, glass, near);
            } else {
                crate::premises::closed_door(b, fr, pal, s, o.kind, u, near, ajar);
            }
        }
    }
}
