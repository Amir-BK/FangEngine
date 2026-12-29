// spots - where a small thing can lie in a house (docs/design/motion-and-things.md, slice 3): on the furniture, on the floor beside a
// bed or along a wall, or leaning against a wall. Pure: a plan, the pieces and what the room holds give the places, in the house's own
// frame, so that the order in which houses are visited changes nothing and checks can ask about 200 houses without streaming them.
//
// Where doors are worked, part of what a room holds is inside the piece it was rolled into (food in the fridge, clothes in the
// wardrobe): behind its fronts, on a shelf or in a drawer of furniture.rs's carcass.
//
// What a piece offers is given in its own measures, as furniture.rs draws it: u across its front, v from its back to its front, h up
// from its bottom. The numbers here are those of the meshes, so that things touch a surface and keep clear of what is modelled on it.

use fang::math::{atan2, cos, sin};
use fang::rng::Rng;
use survival::item::{self, ItemId};

use crate::furniture::{draw_out, hollows, opens, Hollow};
use worldgen::furnish::{
    cell_rooms, door_zone, floor_geo, front_of, rect, room_at, stands_on, FloorGeo, Piece, Rect, ARMCHAIR, BASIN, BATH, BED, BOOKSHELF, CHAIR,
    COFFEE_TABLE, COUNTER, DESK, DRESSER, FRIDGE, NIGHTSTAND, NO_ROOM, PLACED, RUG, SHOE_CABINET, SINK, SOFA, TABLE, TOILET, TV, WARDROBE,
};
use worldgen::houseplan::HousePlan;

pub const NO_PIECE: usize = usize::MAX; // Laid::piece of a thing on the floor
const TRIES: usize = 10;
pub const LEAN: f32 = 1.38; // radians above the floor of a long thing that leans against a wall
const WALL_CLEAR: f64 = 1.0;
const BODY: f64 = 13.0; // a walker's half width, and a little

// What an item's mesh takes up at scale 1, about the point it is built at: x along its length, y across, z up.
#[derive(Clone, Copy)]
pub struct Bounds {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    pub z0: f64,
    pub z1: f64,
}

// A level free part of a piece: u and v from..to, its height and what fits under whatever is above it.
#[derive(Clone, Copy)]
pub struct Area {
    pub u0: f64,
    pub u1: f64,
    pub v0: f64,
    pub v1: f64,
    pub h: f64,
    pub tall: f64,
}

// Where one thing was put.
#[derive(Clone, Copy)]
pub struct Laid {
    pub x: f64, // the middle of what it covers (of a leaning one: where it stands), in the house's plan frame
    pub y: f64,
    pub h: f64, // its bottom above the storey's floor
    pub floor: usize,
    pub turn: f32,  // of its length in that frame; of a leaning one the way into the wall
    pub scale: f64,
    pub lean: bool,
    pub piece: usize, // what it lies on or in (an index into the pieces), or NO_PIECE
    pub inside: bool, // behind the piece's fronts
    pub slide: f64,   // how far the drawer it lies in takes it out, towards the piece's front
    pub ex: f64,      // half of what it covers along x and y, and its height: for keeping things apart
    pub ey: f64,
    pub tall: f64,
}

// The same house for every room of it.
pub struct Home<'a> {
    pub plan: &'a HousePlan,
    pub w: f64,
    pub d: f64,
    pub planned: bool, // the planner made it (a public building's rooms go by halves of cells)
    pub pieces: &'a Vec<Piece>,
    pub built: &'a Vec<BuiltIn>, // what is no piece of furniture and in the way all the same
}

// A box built into a storey, in the plan's x and y and heights over its floor.
#[derive(Clone, Copy)]
pub struct BuiltIn {
    pub floor: usize,
    pub r: Rect,
    pub z0: f64,
    pub z1: f64,
}

// Long things that lean in a corner.
pub fn leans(id: ItemId) -> bool {
    id == item::BAT || id == item::SHOTGUN || id == item::RIFLE || id == item::MOSIN || id == item::GARAND || id == item::WINCHESTER || id == item::AK || id == item::CARBINE || id == item::FIRE_AXE || id == item::CROWBAR || id == item::SLEDGE
}

// A thing on the floor is drawn a little larger than life so that it is seen; on a piece of furniture that looks silly, so it is
// drawn at about its real size.
pub fn furniture_scale(id: ItemId) -> f64 {
    if leans(id) {
        1.0
    } else if id == item::DAYPACK || id == item::FIELD_PACK || id == item::HIKING_PACK || id == item::TACTICAL_PACK {
        0.8
    } else if id == item::JACKET || id == item::HOODIE || id == item::VEST || id == item::CARGO_PANTS || id == item::TEE || id == item::JEANS || id == item::CLOTH || id == item::DIRTY_CLOTHES {
        0.8
    } else if id == item::MEDKIT || id == item::CAP || id == item::BEANIE || id == item::BOONIE || id == item::HELMET || id == item::BANDANA || id == item::SUNGLASSES || id == item::KNIFE || id == item::HATCHET || id == item::MACHETE {
        0.75
    } else if id == item::WOOD {
        0.6
    } else {
        0.7
    }
}

fn wears(id: ItemId) -> bool {
    id == item::CLOTH || id == item::DIRTY_CLOTHES || id == item::JACKET || id == item::HOODIE || id == item::VEST || id == item::CARGO_PANTS || id == item::TEE || id == item::JEANS || id == item::CAP
        || id == item::BEANIE || id == item::BOONIE || id == item::HELMET || id == item::BANDANA || id == item::SUNGLASSES || id == item::DAYPACK || id == item::FIELD_PACK || id == item::HIKING_PACK || id == item::TACTICAL_PACK
}

fn eats(id: ItemId) -> bool {
    let k = item::def(id).kind;
    k == item::Kind::Food || k == item::Kind::Drink || item::filled(id).is_some()
}

// The kinds of furniture a thing is found on, the likeliest first.
fn liked(id: ItemId) -> &'static [u8] {
    if leans(id) {
        &[BED, SOFA, TABLE, DESK]
    } else if eats(id) {
        &[TABLE, COUNTER, SINK, COFFEE_TABLE, DESK, SHOE_CABINET, DRESSER, NIGHTSTAND, BOOKSHELF, TV]
    } else if id == item::BANDAGE || id == item::MEDKIT || id == item::SOAP {
        &[BASIN, NIGHTSTAND, BATH, TOILET, SINK, DRESSER, DESK, TABLE, COUNTER, BOOKSHELF, SHOE_CABINET]
    } else if wears(id) {
        &[BED, CHAIR, SOFA, ARMCHAIR, DRESSER, TABLE, DESK, COFFEE_TABLE]
    } else {
        &[DESK, NIGHTSTAND, TV, BOOKSHELF, DRESSER, SHOE_CABINET, COFFEE_TABLE, TABLE, COUNTER, BED]
    }
}

fn area(out: &mut Vec<Area>, u0: f64, u1: f64, v0: f64, v1: f64, h: f64, tall: f64) {
    if u1 - u0 > 2.0 && v1 - v0 > 2.0 {
        out.push(Area { u0: u0, u1: u1, v0: v0, v1: v1, h: h, tall: tall });
    }
}

// The free parts of the top (and shelves) of a piece; `lamp`: something stands on it.
pub fn areas(p: &Piece, lamp: bool, out: &mut Vec<Area>) {
    out.clear();
    let (w, d) = if p.turn % 2 == 0 { (p.hx * 2.0, p.hy * 2.0) } else { (p.hy * 2.0, p.hx * 2.0) };
    let (hw, hd, h) = (w * 0.5, d * 0.5, p.height);
    const AIR: f64 = 30.0; // nothing above
    match p.kind {
        // a bowl in the middle of the table
        TABLE => {
            let top = h - 2.0;
            area(out, -hw + 1.0, -5.5, -hd + 1.0, hd - 1.0, top, AIR);
            area(out, 5.5, hw - 1.0, -hd + 1.0, hd - 1.0, top, AIR);
            area(out, -5.5, 5.5, 5.5, hd - 1.0, top, AIR);
            area(out, -5.5, 5.5, -hd + 1.0, -5.5, top, AIR);
        }
        COUNTER => area(out, -hw + 1.0, hw - 1.0, -hd + 2.0, hd - 1.5, h, AIR),
        // the edges beside the bowl
        SINK => {
            let top = h - 6.0;
            area(out, -hw + 0.3, -hw * 0.6 - 0.2, -hd + 2.0, hd - 1.5, top, AIR);
            area(out, hw * 0.6 + 0.2, hw - 0.3, -hd + 2.0, hd - 1.5, top, AIR);
        }
        // a box at the back left, a sheet of paper in the middle
        DESK => {
            let top = h - 1.5 + 0.25;
            area(out, -hw + 1.0, -hw + 12.5, -hd + 11.0, hd - 1.0, top, AIR);
            area(out, -hw + 12.5, -4.5, -hd + 1.0, hd - 1.0, top, AIR);
            area(out, 5.5, hw - 1.0, -hd + 1.0, hd - 1.0, top, AIR);
            area(out, -4.5, 5.5, -hd + 1.0, -0.5, top, AIR);
        }
        // under the shade of the lamp only what is low
        NIGHTSTAND => {
            if lamp {
                area(out, -hw + 0.3, hw - 0.3, 3.2, hd - 0.2, h, 6.8);
                area(out, -hw + 0.3, hw - 0.3, -hd + 0.2, -3.2, h, 6.8);
                area(out, 3.2, hw - 0.2, -3.2, 3.2, h, 6.8);
                area(out, -hw + 0.2, -3.2, -3.2, 3.2, h, 6.8);
            } else {
                area(out, -hw + 0.5, hw - 0.5, -hd + 0.5, hd - 0.5, h, AIR);
            }
        }
        // a vase at the left, folded linen at the right
        DRESSER => {
            let top = h - 4.0;
            area(out, -hw * 0.55 + 3.2, hw * 0.2 - 0.3, -hd + 0.5, hd - 0.5, top, AIR);
            area(out, hw * 0.65 + 0.3, hw - 0.3, -hd + 0.5, hd - 0.5, top, AIR);
            area(out, hw * 0.2 - 0.3, hw * 0.65 + 0.3, hd * 0.3 + 0.3, hd - 0.3, top, AIR);
            area(out, hw * 0.2, hw * 0.65, -hd * 0.4, hd * 0.3, top + 2.0, AIR);
        }
        // beside the books on each shelf, and on top
        BOOKSHELF => {
            let mut books: Vec<crate::furniture::Book> = Vec::new();
            crate::furniture::books(w, h, p.tint, &mut books);
            let shelves = crate::furniture::shelves(h);
            let step = (h - 2.0) / shelves as f64;
            for s in 0..shelves {
                let mut end = -hw + 1.8;
                for i in 0..books.len() {
                    if books[i].shelf == s {
                        end = books[i].u1;
                    }
                }
                area(out, end + 0.3, hw - 2.0, -hd + 1.4, hd - 0.5, s as f64 * step + 1.6, step - 2.4);
            }
            if h <= 58.0 {
                area(out, -hw + 0.5, hw - 0.5, -hd + 0.5, hd - 0.5, h, AIR);
            }
        }
        // beside the set, before what stands there at the back
        TV => {
            let top = crate::furniture::TV_STAND;
            if crate::furniture::tv_side(p.house) < 0.0 {
                area(out, 1.6, hw - 0.3, 0.6, hd - 0.2, top, AIR);
            } else {
                area(out, -hw + 0.3, -1.6, 0.6, hd - 0.2, top, AIR);
            }
        }
        // a book and a cup
        COFFEE_TABLE => {
            let top = h - 1.2;
            area(out, -hw + 0.5, -hw * 0.5 - 0.3, -hd + 0.5, hd - 0.5, top, AIR);
            area(out, -hw * 0.05 + 0.3, hw * 0.45 - 2.3, -hd + 0.5, hd - 0.5, top, AIR);
            area(out, hw * 0.45 + 2.3, hw - 0.5, -hd + 0.5, hd - 0.5, top, AIR);
            area(out, -hw * 0.5 - 0.3, -hw * 0.05 + 0.3, hd * 0.35 + 0.3, hd - 0.5, top, AIR);
        }
        SOFA | ARMCHAIR => {
            let arm = if w > 40.0 { 7.0 } else { 6.0 };
            area(out, -hw + arm + 0.3, hw - arm - 0.3, -hd + 10.8, hd - 0.8, 14.5, AIR);
        }
        CHAIR => area(out, -hw + 0.3, hw - 0.3, -hd + 2.3, hd - 0.3, 15.0, AIR),
        // on the duvet, below its turned-down top
        BED => area(out, -hw + 1.0, hw - 1.0, -hd + 26.5, hd - 1.0, 17.8, AIR),
        // the rims
        BATH => {
            area(out, -hw + 8.0, hw - 0.5, hd - 3.9, hd - 0.1, h - 3.0, AIR);
            area(out, -hw + 8.0, hw - 0.5, -hd + 0.1, -hd + 3.9, h - 3.0, AIR);
        }
        TOILET => area(out, -hw + 0.6, hw - 0.6, -hd + 0.2, -hd + 6.8, h, AIR),
        BASIN => {
            area(out, 1.2, hw - 0.1, -hd + 0.1, -hd + 4.9, h - 5.0, AIR);
            area(out, -hw + 0.1, -1.2, -hd + 0.1, -hd + 4.9, h - 5.0, AIR);
        }
        // a vase at the left
        SHOE_CABINET => area(out, -hw * 0.45 + 3.9, hw - 0.3, -hd + 0.4, hd - 0.4, h - 3.0, AIR),
        _ => {}
    }
}

// What a thing may not be in: a box in the plan frame, heights above the storey's floor.
#[derive(Clone, Copy)]
struct Taken {
    r: Rect,
    z0: f64,
    z1: f64,
    piece: usize, // whose box this is, or NO_PIECE
}

fn clear(taken: &Vec<Taken>, on: usize, r: &Rect, z0: f64, z1: f64) -> bool {
    for i in 0..taken.len() {
        let t = &taken[i];
        if (on == NO_PIECE || t.piece != on) && t.z0 < z1 - 0.05 && z0 < t.z1 - 0.05 && t.r.hits(r) {
            return false;
        }
    }
    true
}

// The rooms of a storey as the placing needs them.
struct Room<'a> {
    home: &'a Home<'a>,
    floor: usize,
    room: usize,
    geo: FloorGeo,
    cells: Vec<i32>,
    taken: Vec<Taken>,
}

impl Room<'_> {
    fn holds(&self, x: f64, y: f64) -> bool {
        let h = self.home;
        // (beyond an outer wall is outside, though the room lookups would take it for the room inside)
        if x <= 0.0 || y <= 0.0 || x >= h.w || y >= h.d {
            return false;
        }
        // (a piece a file put into a wall is in no room: anywhere in the house will do for its things)
        if self.room == NO_ROOM {
            return true;
        }
        let r = if h.planned {
            room_at(&self.cells, h.plan, h.w, h.d, x, y)
        } else {
            h.plan.floors[self.floor].room_at(x * (h.plan.cw as f64) / h.w, y * (h.plan.ch as f64) / h.d, h.plan.cw, h.plan.ch)
        };
        r >= 0 && r as usize == self.room
    }

    // Does a box on the floor stand clear of everything, inside the room?
    fn on_floor(&self, r: &Rect, tall: f64, window_too: bool) -> bool {
        if !(self.holds(r.x0, r.y0) && self.holds(r.x1, r.y1) && self.holds(r.x0, r.y1) && self.holds(r.x1, r.y0)) {
            return false;
        }
        let grown = r.grown(WALL_CLEAR);
        for i in 0..self.geo.walls.len() {
            if self.geo.walls[i].r.hits(&grown) {
                return false;
            }
        }
        for i in 0..self.geo.stairs.len() {
            if self.geo.stairs[i].r.grown(5.0).hits(r) {
                return false;
            }
        }
        for i in 0..self.geo.holes.len() {
            let h = &self.geo.holes[i];
            // a door's leaf stands open beside it
            if h.door {
                let z = door_zone(h);
                let wide = if h.along_x { rect(z.x0 - 42.0, z.y0 + 8.0, z.x1 + 42.0, z.y1 - 8.0) } else { rect(z.x0 + 8.0, z.y0 - 42.0, z.x1 - 8.0, z.y1 + 42.0) };
                if wide.hits(r) {
                    return false;
                }
            } else if window_too {
                let z = if h.along_x { rect(h.lo, h.t0 - 14.0, h.hi, h.t1 + 14.0) } else { rect(h.t0 - 14.0, h.lo, h.t1 + 14.0, h.hi) };
                if z.hits(r) {
                    return false;
                }
            }
        }
        clear(&self.taken, NO_PIECE, r, 0.0, tall)
    }

    // Can a walker stand somewhere near enough to take what lies at (x, y)? Otherwise it would be in a nook behind the furniture.
    fn reachable(&self, x: f64, y: f64) -> bool {
        for r in [18.0, 30.0, 42.0] {
            for n in 0..16 {
                let a = (n as f32) * 0.3926991;
                let (px, py) = (x + (cos(a) as f64) * r, y + (sin(a) as f64) * r);
                // (the line to it stays in the room: no wall between)
                if self.holds(px, py) && self.holds((px + x) * 0.5, (py + y) * 0.5) && !self.in_wall((px + x) * 0.5, (py + y) * 0.5) && self.stands(px, py) {
                    return true;
                }
            }
        }
        false
    }

    fn in_wall(&self, x: f64, y: f64) -> bool {
        self.geo.walls.iter().any(|w| w.r.has(x, y))
    }

    fn stands(&self, x: f64, y: f64) -> bool {
        let near = |r: &Rect| {
            let (dx, dy) = (x - x.max(r.x0).min(r.x1), y - y.max(r.y0).min(r.y1));
            dx * dx + dy * dy < BODY * BODY
        };
        for i in 0..self.geo.walls.len() {
            if near(&self.geo.walls[i].r) {
                return false;
            }
        }
        for i in 0..self.geo.stairs.len() {
            if near(&self.geo.stairs[i].r) {
                return false;
            }
        }
        for n in 0..self.home.pieces.len() {
            let p = &self.home.pieces[n];
            if p.floor == self.floor && p.blocks && p.state != PLACED && near(&p.rect()) {
                return false;
            }
        }
        true
    }

    fn take(&mut self, l: &Laid) {
        self.taken.push(Taken { r: rect(l.x - l.ex, l.y - l.ey, l.x + l.ex, l.y + l.ey), z0: l.h, z1: l.h + l.tall, piece: NO_PIECE });
    }

    // On the floor at (x, y), its length along `turn`.
    fn lie(&self, b: &Bounds, x: f64, y: f64, turn: f32) -> Option<Laid> {
        let (c, s) = ((cos(turn) as f64).abs(), (sin(turn) as f64).abs());
        let (long, wide) = (b.x1 - b.x0, b.y1 - b.y0);
        let (ex, ey) = ((c * long + s * wide) * 0.5, (s * long + c * wide) * 0.5);
        let r = rect(x - ex, y - ey, x + ex, y + ey);
        if !self.on_floor(&r, b.z1 - b.z0, false) || !self.reachable(x, y) {
            return None;
        }
        Some(Laid { x: x, y: y, h: 1.0, floor: self.floor, turn: turn, scale: 1.0, lean: false, piece: NO_PIECE, inside: false, slide: 0.0, ex: ex, ey: ey, tall: b.z1 - b.z0 })
    }

    // Leaning against the face of a wall, somewhere along the room's walls.
    fn against(&self, b: &Bounds, rng: &mut Rng) -> Option<Laid> {
        let long = b.x1 - b.x0;
        let out = long * (cos(LEAN) as f64);
        let tall = long * (sin(LEAN) as f64) + 2.0;
        let wide = b.y1 - b.y0;
        let mut spots: Vec<(f64, f64, f32)> = Vec::new();
        for i in 0..self.geo.walls.len() {
            let w = &self.geo.walls[i];
            let (lo, hi) = if w.along_x { (w.r.x0, w.r.x1) } else { (w.r.y0, w.r.y1) };
            for side in 0..2 {
                let into = if side == 0 { 1.0 } else { -1.0 };
                let face = if w.along_x { if side == 0 { w.r.y1 } else { w.r.y0 } } else if side == 0 { w.r.x1 } else { w.r.x0 };
                let v = face + into * (out + 1.6);
                let turn: f32 = if w.along_x { -(into as f32) * 1.5707964 } else if side == 0 { 3.1415927 } else { 0.0 };
                let mut u = lo + wide;
                while u < hi - wide {
                    spots.push(if w.along_x { (u, v, turn) } else { (v, u, turn) });
                    u += 7.0;
                }
            }
        }
        let n = spots.len();
        if n == 0 {
            return None;
        }
        let start = (rng.next_f32() * (n as f32)) as usize % n;
        for k in 0..n {
            let (x, y, turn) = spots[(start + k * 7) % n];
            let (dx, dy) = (cos(turn) as f64, sin(turn) as f64);
            // from where it stands to where it touches the wall
            let tip = out + 0.5;
            let along = dy.abs() * (wide * 0.5) + dx.abs() * 0.5;
            let across = dx.abs() * (wide * 0.5) + dy.abs() * 0.5;
            let r = rect(x.min(x + dx * tip) - along, y.min(y + dy * tip) - across, x.max(x + dx * tip) + along, y.max(y + dy * tip) + across);
            // the wall itself is what it touches
            if !self.reachable(x, y) || !self.on_floor(&rect(r.x0 + dx.max(0.0) * 1.2, r.y0 + dy.max(0.0) * 1.2, r.x1 + dx.min(0.0) * 1.2, r.y1 + dy.min(0.0) * 1.2), tall, true) {
                continue;
            }
            return Some(Laid { x: x, y: y, h: 1.0, floor: self.floor, turn: turn, scale: 1.0, lean: true, piece: NO_PIECE, inside: false, slide: 0.0, ex: (r.x1 - r.x0) * 0.5, ey: (r.y1 - r.y0) * 0.5, tall: tall });
        }
        None
    }

    // Anywhere on the floor: beside a bed, then along the walls, then in the open.
    fn floor_spot(&self, id: ItemId, b: &Bounds, rng: &mut Rng) -> Option<Laid> {
        if leans(id) {
            if let Some(l) = self.against(b, rng) {
                return Some(l);
            }
        }
        let wide = b.y1 - b.y0;
        let pieces = self.home.pieces;
        for i in 0..pieces.len() {
            let p = &pieces[i];
            if p.floor != self.floor || p.room != self.room || p.kind != BED || p.state == PLACED {
                continue;
            }
            let (fx, fy) = front_of(p.turn);
            let (hw, hd) = if p.turn % 2 == 0 { (p.hx, p.hy) } else { (p.hy, p.hx) };
            for _n in 0..6 {
                let side = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
                let u = side * (hw + wide * 0.5 + 2.0 + 6.0 * rng.next_f32() as f64);
                let v = (rng.next_f32() as f64 - 0.5) * hd;
                // along the bed
                let turn = atan2(fy as f32, fx as f32) + (rng.next_f32() - 0.5) * 0.4;
                if let Some(l) = self.lie(b, p.x + fy * u + fx * v, p.y - fx * u + fy * v, turn) {
                    return Some(l);
                }
            }
        }
        for i in 0..self.geo.walls.len() * 4 {
            let w = &self.geo.walls[(rng.next_f32() * (self.geo.walls.len() as f32)) as usize % self.geo.walls.len()];
            let t = rng.next_f32() as f64;
            let off = wide * 0.5 + 2.5 + (i % 3) as f64 * 3.0;
            let (x, y, turn) = if w.along_x {
                let side = if rng.next_f32() < 0.5 { w.r.y0 - off } else { w.r.y1 + off };
                (w.r.x0 + (w.r.x1 - w.r.x0) * t, side, 0.0)
            } else {
                let side = if rng.next_f32() < 0.5 { w.r.x0 - off } else { w.r.x1 + off };
                (side, w.r.y0 + (w.r.y1 - w.r.y0) * t, 1.5707964)
            };
            if let Some(l) = self.lie(b, x, y, turn + (rng.next_f32() - 0.5) * 0.3) {
                return Some(l);
            }
        }
        if self.room == NO_ROOM {
            return None;
        }
        // a grid over the room, from a place of its own
        let cell_x = self.home.w / (self.home.plan.cw as f64);
        let cell_y = self.home.d / (self.home.plan.ch as f64);
        let rects = &self.home.plan.floors[self.floor].rooms[self.room].rects;
        let mut spots: Vec<(f64, f64)> = Vec::new();
        for q in 0..rects.len() {
            let c = rects[q];
            let mut y = c[1] * cell_y + 4.0;
            while y < (c[3] + 0.5) * cell_y {
                let mut x = c[0] * cell_x + 4.0;
                while x < (c[2] + 0.5) * cell_x {
                    spots.push((x, y));
                    x += 7.0;
                }
                y += 7.0;
            }
        }
        let n = spots.len();
        if n == 0 {
            return None;
        }
        let start = (rng.next_f32() * (n as f32)) as usize % n;
        for k in 0..n {
            let (x, y) = spots[(start + k) % n];
            for quarter in 0..2 {
                if let Some(l) = self.lie(b, x, y, (quarter as f32) * 1.5707964) {
                    return Some(l);
                }
            }
        }
        None
    }

    // A free place inside piece `at`, on a shelf or in a drawer, for a thing that one can stand before and take.
    fn in_piece(&self, id: ItemId, b: &Bounds, at: usize, rng: &mut Rng) -> Option<Laid> {
        let p = self.home.pieces[at];
        let (w, d) = if p.turn % 2 == 0 { (p.hx * 2.0, p.hy * 2.0) } else { (p.hy * 2.0, p.hx * 2.0) };
        let mut free: Vec<Hollow> = Vec::new();
        hollows(p.kind, w, d, p.height, &mut free);
        if free.is_empty() {
            return None;
        }
        let (fx, fy) = front_of(p.turn);
        let along = atan2(-fx as f32, fy as f32);
        let scale = furniture_scale(id);
        let (long, wide, tall) = ((b.x1 - b.x0) * scale, (b.y1 - b.y0) * scale, (b.z1 - b.z0) * scale);
        let start = (rng.next_f32() * (free.len() as f32)) as usize % free.len();
        for k in 0..free.len() {
            let a = free[(start + k) % free.len()];
            if tall > a.tall {
                continue;
            }
            for t in 0..TRIES {
                let quarter = if t % 2 == 0 { 0.0 } else { 1.5707964 };
                let turn = quarter + if t < TRIES - 2 { (rng.next_f32() - 0.5) * 0.3 } else { 0.0 };
                let (c, s) = ((cos(turn) as f64).abs(), (sin(turn) as f64).abs());
                let (eu, ev) = ((c * long + s * wide) * 0.5, (s * long + c * wide) * 0.5);
                let (room_u, room_v) = (a.u1 - a.u0 - 2.0 * eu, a.v1 - a.v0 - 2.0 * ev);
                if room_u < 0.0 || room_v < 0.0 {
                    continue;
                }
                let u = a.u0 + eu + room_u * rng.next_f32() as f64;
                // towards the front, where it is seen
                let v = a.v1 - ev - room_v * 0.6 * rng.next_f32() as f64;
                let (x, y) = (p.x + fy * u + fx * v, p.y - fx * u + fy * v);
                let (ex, ey) = if p.turn % 2 == 0 { (eu, ev) } else { (ev, eu) };
                let r = rect(x - ex, y - ey, x + ex, y + ey);
                let h = p.base + a.h;
                // (one stands before the front)
                let out = d * 0.5 + 1.0;
                let front = (p.x + fy * u + fx * out, p.y - fx * u + fy * out);
                if !clear(&self.taken, at, &r, h, h + tall) || !self.reachable(front.0, front.1) {
                    continue;
                }
                let slide = if a.slide { draw_out(d) } else { 0.0 };
                return Some(Laid { x: x, y: y, h: h, floor: p.floor, turn: along + turn, scale: scale, lean: false, piece: at, inside: true, slide: slide, ex: ex, ey: ey, tall: tall });
            }
        }
        None
    }

    // A free place on top of one of the pieces `on`: the likeliest kind first, the thing's own piece a little likelier.
    fn on_piece(&self, id: ItemId, b: &Bounds, own: usize, on: &Vec<usize>, rng: &mut Rng) -> Option<Laid> {
        let order = liked(id);
        let mut list: Vec<(f32, usize)> = Vec::new();
        for i in 0..on.len() {
            let p = &self.home.pieces[on[i]];
            for r in 0..order.len() {
                if order[r] == p.kind {
                    let near = if on[i] == own { -2.5 } else { 0.0 };
                    list.push((r as f32 + near + rng.next_f32() * 3.5, on[i]));
                }
            }
        }
        list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let scale = furniture_scale(id);
        let mut free: Vec<Area> = Vec::new();
        for n in 0..list.len() {
            let at = list[n].1;
            let p = self.home.pieces[at];
            let lamp = self.home.pieces.iter().any(|q| q.state != PLACED && stands_on(q, &p));
            areas(&p, lamp, &mut free);
            if free.is_empty() {
                continue;
            }
            let (fx, fy) = front_of(p.turn);
            let along = atan2(-fx as f32, fy as f32); // the piece's u
            let start = (rng.next_f32() * (free.len() as f32)) as usize % free.len();
            for k in 0..free.len() {
                let a = free[(start + k) % free.len()];
                let (long, wide, tall) = ((b.x1 - b.x0) * scale, (b.y1 - b.y0) * scale, (b.z1 - b.z0) * scale);
                if tall > a.tall {
                    continue;
                }
                for t in 0..TRIES {
                    // across the front or front to back, a little askew
                    let quarter = if t % 2 == 0 { 0.0 } else { 1.5707964 };
                    let skew = if t < TRIES - 2 { (rng.next_f32() - 0.5) * 0.6 } else { 0.0 };
                    let turn = quarter + skew;
                    let (c, s) = ((cos(turn) as f64).abs(), (sin(turn) as f64).abs());
                    let (eu, ev) = ((c * long + s * wide) * 0.5, (s * long + c * wide) * 0.5);
                    let (room_u, room_v) = (a.u1 - a.u0 - 2.0 * eu, a.v1 - a.v0 - 2.0 * ev);
                    if room_u < 0.0 || room_v < 0.0 {
                        continue;
                    }
                    let u = a.u0 + eu + room_u * rng.next_f32() as f64;
                    let v = a.v0 + ev + room_v * rng.next_f32() as f64;
                    let (x, y) = (p.x + fy * u + fx * v, p.y - fx * u + fy * v);
                    let (ex, ey) = if p.turn % 2 == 0 { (eu, ev) } else { (ev, eu) };
                    let r = rect(x - ex, y - ey, x + ex, y + ey);
                    let h = p.base + a.h;
                    if self.geo.walls.iter().any(|w| w.r.hits(&r)) || !clear(&self.taken, at, &r, h, h + tall) || !self.reachable(x, y) {
                        continue;
                    }
                    return Some(Laid { x: x, y: y, h: h, floor: p.floor, turn: along + turn, scale: scale, lean: false, piece: at, inside: false, slide: 0.0, ex: ex, ey: ey, tall: tall });
                }
            }
        }
        None
    }
}

// What stands in a room, as boxes a thing keeps out of. A rug is flat, and of a chair only the seat and the back are solid.
fn solid(p: &Piece, n: usize, out: &mut Vec<Taken>) {
    if p.kind == RUG {
        return;
    }
    if p.kind == CHAIR {
        out.push(Taken { r: p.rect(), z0: 0.0, z1: 15.0, piece: n });
        let (fx, fy) = front_of(p.turn);
        let (hw, hd) = if p.turn % 2 == 0 { (p.hx, p.hy) } else { (p.hy, p.hx) };
        let (x, y) = (p.x - fx * (hd - 1.2), p.y - fy * (hd - 1.2));
        let (ex, ey) = if p.turn % 2 == 0 { (hw, 1.2) } else { (1.2, hw) };
        out.push(Taken { r: rect(x - ex, y - ey, x + ex, y + ey), z0: 15.0, z1: p.height, piece: n });
        return;
    }
    out.push(Taken { r: p.rect(), z0: p.base, z1: p.base + p.height, piece: n });
}

// How often a thing rolled into a piece that opens is inside it.
fn kept_in(kind: u8) -> f32 {
    if kind == FRIDGE {
        0.9
    } else if kind == WARDROBE {
        0.8
    } else {
        0.6
    }
}

// Where the things of one room lie. `things`: the item of each, and the piece it was rolled into (NO_PIECE: the floor). `own`: the
// pieces it may use (those of the room, or one that a file placed). `bounds`: of every item. `seed` is the room's; nothing of the
// roll's own draws is used. A thing that nothing has room for is None.
// `openable`: the house's furniture opens (doors are worked there), so things may be inside it.
pub fn lay(home: &Home, floor: usize, room: usize, own: &Vec<usize>, things: &Vec<(ItemId, usize)>, bounds: &Vec<Bounds>, seed: u32, openable: bool, out: &mut Vec<Option<Laid>>) {
    out.clear();
    if things.is_empty() {
        return;
    }
    let mut r = Room { home: home, floor: floor, room: room, geo: floor_geo(home.plan, home.w, home.d, floor), cells: cell_rooms(home.plan, floor), taken: Vec::new() };
    for n in 0..home.pieces.len() {
        let p = &home.pieces[n];
        // the seed's alone, so that no line of a file moves a thing; and a placed piece itself
        if p.floor == floor && (p.state != PLACED || own.contains(&n)) {
            solid(p, n, &mut r.taken);
        }
    }
    for q in home.built.iter() {
        if q.floor == floor {
            r.taken.push(Taken { r: q.r, z0: q.z0, z1: q.z1, piece: NO_PIECE });
        }
    }
    let mut rng = Rng::new(seed);
    for i in 0..things.len() {
        let (id, at) = things[i];
        let b = bounds[id as usize];
        // long things lean in a corner as often as they lie about
        let first_floor = at == NO_PIECE || (leans(id) && rng.next_f32() < 0.6);
        let mut laid = None;
        if openable && at != NO_PIECE && opens(home.pieces[at].kind) && rng.next_f32() < kept_in(home.pieces[at].kind) {
            laid = r.in_piece(id, &b, at, &mut rng);
        }
        if laid.is_none() && first_floor {
            laid = r.floor_spot(id, &b, &mut rng);
        }
        if laid.is_none() {
            laid = r.on_piece(id, &b, at, own, &mut rng);
        }
        if laid.is_none() {
            laid = r.floor_spot(id, &b, &mut rng);
        }
        if let Some(l) = laid {
            r.take(&l);
        }
        out.push(laid);
    }
}
