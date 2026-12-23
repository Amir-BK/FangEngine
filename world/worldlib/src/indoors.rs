// indoors - what a furniture line means in the world's houses (docs/design/edits.md, "Furniture"), for whoever asks: the check of an
// edit file (editcheck), the console (editor_rooms.rs) and edit mode (pointer_rooms.rs). Plans and furniture are made here, so that no answer
// depends on what is loaded; and what a look meets indoors and the line that puts a piece there.

use worldgen::edits::{self, chunk_of, Edits, PiecePlace, PieceRemoval, ALL_FURNITURE, FURNITURE};
use worldgen::furnish::{self, floor_geo, front_of, may_rise, rect, Piece, Rect, AT_WINDOW, CEILING, HUNG_GAP, IN_AIR, IN_DOORWAY, IN_PIECE, IN_WALL, MIRROR, NO_WALL, ON_STAIRS, OUTER_T, PICTURE, PLACED, REMOVED, TABLE_LAMP, TOO_HIGH, WALL_GAP};
use worldgen::organic_rng::js_atan2;
use worldgen::terrain::{Ctx, STOREY};

use crate::airfield;
use crate::housechange::{self, same_line};
use crate::sites;
use crate::housewalk::{self, enter_box, footprint_away, holds, looks, piece_at, piece_block, quarter, to_local, to_world, Block, HouseWalk, PlanSlot, GROUND_UP, NOT_APPLIED};
use crate::survive_loot::piece_key;
use crate::town::{self, HouseSpec};
use crate::world::World;

const REACH: f64 = 600.0; // no house's footprint is farther than this from its middle
const TURN_OFF: f64 = 10.0; // degrees a line's turn may be off before it is said
const KEPT: usize = 8; // houses kept furnished for looks and commands
const NEAR_WALKER: f64 = 80.0; // a house this near a walker is asked whether one of its pieces holds him

pub const FACE_FLOOR: u8 = 0; // what a look met indoors (Met::face): a floor,
pub const FACE_WALL: u8 = 1; // a wall or a shut door,
pub const FACE_TOP: u8 = 2; // the top of a piece,
pub const FACE_SIDE: u8 = 3; // or its side

// What a look met indoors.
#[derive(Clone, Copy)]
pub struct Met {
    pub house: HouseSpec,
    pub floor: usize, // the storey, by the height of what was hit
    pub face: u8,
    pub a: f64, // the point, in the house's frame
    pub f: f64,
    pub z: f64,                        // and its height
    pub out: (f64, f64),               // of a wall: the way its face looks, in the house's frame
    pub piece: Option<(usize, Piece)>, // the piece met, and its place in the house's list
}

// Houses furnished for the console's and edit mode's own use, so that what they find does not depend on which rooms are made or open:
// the last few, each with the world's edits on it when it is asked for.
pub struct Copies {
    list: Vec<(u32, PlanSlot)>, // the world's epoch when it was made
    keep: usize,                // as many as this stay: at least what the last `ready` needed
    pub paced: bool,            // set by edit mode's aim: a look furnishes at most one house a frame (`ready`)
    pub without: Vec<usize>,    // pieces that looks go through, by their place in the list of the house at `without_at` (the lot's
    pub without_at: (f64, f64), // origin): the one that edit mode has in the hand, and what stands on it
}

impl Copies {
    pub fn new() -> Copies {
        Copies { list: Vec::new(), keep: KEPT, paced: false, without: Vec::new(), without_at: (0.0, 0.0) }
    }

    // How many houses are kept furnished (the checks).
    pub fn len(&self) -> usize {
        self.list.len()
    }

    fn find(&self, w: &World, s: &HouseSpec) -> Option<usize> {
        for at in 0..self.list.len() {
            if self.list[at].0 == w.epoch && housechange::same(&self.list[at].1.spec, s) {
                return Some(at);
            }
        }
        None
    }

    // The house `s` furnished; None: a house without rooms. It is furnished now if it is not kept.
    pub fn get(&mut self, w: &World, s: &HouseSpec) -> Option<&PlanSlot> {
        match self.find(w, s) {
            Some(at) => {
                let kept = self.list.remove(at);
                self.list.push(kept);
            }
            None => {
                let slot = furnished(w, s)?;
                self.list.push((w.epoch, slot));
                while self.list.len() > self.keep {
                    self.list.remove(0);
                }
            }
        }
        let n = self.list.len() - 1;
        if self.list[n].1.stamp != w.edits_stamp {
            self.list[n].1.apply(&w.cache.edits, w.edits_stamp);
        }
        Some(&self.list[n].1)
    }

    // Edit mode's limit on what a frame may cost: are all the houses of `need` furnished? If not, one of those missing is furnished
    // now, and the aim has no target until a later frame finds them all. (The console's commands go by `get` and make all they need
    // at once.) All that are needed are kept, however many, so that this comes to an end.
    pub fn ready(&mut self, w: &World, need: &Vec<HouseSpec>) -> bool {
        self.keep = need.len().max(KEPT);
        // those that are there first to the back, out of the way of what is dropped
        for i in 0..need.len() {
            if self.find(w, &need[i]).is_some() {
                self.get(w, &need[i]);
            }
        }
        let mut made = false;
        for i in 0..need.len() {
            if self.find(w, &need[i]).is_none() {
                if made {
                    return false;
                }
                made = self.get(w, &need[i]).is_some();
            }
        }
        true
    }

    // The house `s` as the edits `e` would leave it, on the kept copy; the next `get` puts the world's edits on it again.
    pub fn with(&mut self, w: &World, s: &HouseSpec, e: &Edits) -> Option<&PlanSlot> {
        self.get(w, s)?;
        let n = self.list.len() - 1;
        self.list[n].1.apply(e, NOT_APPLIED);
        Some(&self.list[n].1)
    }
}

// The houses of the world, as its edits leave it, whose footprint is within r of (x, y): the lots', the placed, the outposts' and an
// airfield's hangar and control tower.
pub fn houses(w: &mut World, x: f64, y: f64, r: f64) -> Vec<HouseSpec> {
    let seed = w.seed;
    let mut out = Vec::new();
    let mut listed = Vec::new();
    let mut posts = Vec::new();
    let far = r + edits::HOUSE_OFF + REACH;
    for cy in chunk_of(y - far)..(chunk_of(y + far) + 1) {
        for cx in chunk_of(x - far)..(chunk_of(x + far) + 1) {
            let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
            listed.clear();
            posts.clear();
            town::houses(&ctx, cx, cy, 0.0, &mut listed);
            airfield::add_lots(&ctx, cx, cy, &mut posts);
            for i in 0..listed.len() {
                posts.push(listed[i].0);
            }
            for i in 0..posts.len() {
                if footprint_away(&posts[i], x, y) <= r {
                    out.push(posts[i]);
                }
            }
        }
    }
    out
}

// The house's plan with all its furniture. None: a house without rooms.
pub fn furnished(w: &World, s: &HouseSpec) -> Option<PlanSlot> {
    if !housewalk::may_open(s) {
        return None;
    }
    let mut slot = PlanSlot::new(&w.seed, s, 0, 0);
    if !housewalk::fits(s, &slot.plan) {
        return None;
    }
    while !slot.ready() {
        slot.furnish_next(&w.seed, s);
    }
    Some(slot)
}

// A number to a tenth, as a furniture line is written.
pub fn tenth(v: f64) -> String {
    format!("{:.1}", (v * 10.0).round() / 10.0 + 0.0)
}

// The way a vector of the world looks, in degrees: 0 east, 90 south.
pub fn degrees(x: f64, y: f64) -> f64 {
    let mut d = (js_atan2(y, x) * (180.0 / 3.141592653589793) * 10.0).round() / 10.0;
    if d < 0.0 {
        d += 360.0;
    }
    if d >= 360.0 {
        d -= 360.0;
    }
    d + 0.0
}

// The lamps that go with pieces taken, as an answer says it: `named` pieces and `lamps` on them.
pub fn and_lamps(named: usize, lamps: usize) -> String {
    if lamps == 0 {
        String::new()
    } else if lamps > 1 {
        format!(", and the {} lamps on them", lamps)
    } else if named == 1 {
        String::from(", and the lamp on it")
    } else {
        String::from(", and the lamp on one of them")
    }
}

// The nearest piece of a kind on a floor to (x, y), in the houses given: how far it is and where.
pub fn nearest(w: &World, list: &Vec<HouseSpec>, g: &PieceRemoval) -> Option<(f64, f64, f64)> {
    let mut best: Option<(f64, f64, f64)> = None;
    for s in list.iter() {
        let slot = match furnished(w, s) {
            Some(v) => v,
            None => continue,
        };
        for p in slot.pieces.iter() {
            if p.kind != g.kind || p.floor + 1 != g.floor as usize || p.floor >= s.storeys as usize {
                continue;
            }
            let (x, y) = piece_at(s, p);
            let d = ((x - g.x) * (x - g.x) + (y - g.y) * (y - g.y)).sqrt();
            let nearer = match best {
                Some(b) => d < b.0,
                None => true,
            };
            if nearer {
                best = Some((d, x, y));
            }
        }
    }
    best
}

// The line of `e` whose piece is at place `n` of a house's furnished list, edited with `e`: the placed ones come after the seed's, in
// the order of their lines.
pub fn line_of(slot: &PlanSlot, e: &Edits, n: usize) -> Option<u32> {
    let mut at = 0;
    while at < slot.pieces.len() && slot.pieces[at].state != PLACED {
        at += 1;
    }
    if n < at {
        return None;
    }
    for i in 0..e.pieces_placed.len() {
        if slot.placed_piece(&e.pieces_placed[i]).is_some() {
            if at == n {
                return Some(e.pieces_placed[i].line);
            }
            at += 1;
        }
    }
    None
}

// The four ways a piece of the house can look, in degrees of the world.
fn fitting(s: &HouseSpec) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for q in 0..4u8 {
        let (x, y) = looks(s, q);
        let d = degrees(x, y);
        let mut at = 0;
        while at < out.len() && out[at] < d {
            at += 1;
        }
        out.insert(at, d);
    }
    out
}

// What is wrong with the piece of line `g` in one house, in words, in the order of their weight.
fn wrong_in(slot: &PlanSlot, e: &Edits, g: &PiecePlace, p: Piece) -> Vec<String> {
    let s = slot.spec;
    let mut out: Vec<String> = Vec::new();
    let mut me = 0;
    while me < slot.pieces.len() && line_of(slot, e, me) != Some(g.line) {
        me += 1;
    }
    for t in slot.trouble(me, p).iter() {
        out.push(match t.code {
            IN_WALL => String::from("in a wall"),
            ON_STAIRS => String::from("on the stairs"),
            IN_PIECE => {
                let name = FURNITURE[slot.pieces[t.other].kind as usize];
                match line_of(slot, e, t.other) {
                    Some(l) => format!("in the {} of line {}", name, l),
                    None => format!("in the seed's {}", name),
                }
            }
            IN_DOORWAY => String::from("in a doorway"),
            AT_WINDOW => String::from("before a window that is lower than it is high"),
            IN_AIR => String::from("hangs in the air, with nothing under it"),
            NO_WALL => String::from("no wall behind it"),
            TOO_HIGH => format!("through the ceiling: up and high together are at most {}", CEILING),
            _ => String::from("a door or the stairs can no longer be reached"),
        });
    }
    for i in 0..e.pieces_placed.len() {
        let q = e.pieces_placed[i];
        if q.line >= g.line {
            continue;
        }
        if let Some(o) = slot.placed_piece(&q) {
            if piece_key(0, &o) == piece_key(0, &p) {
                out.push(format!("at the very place of line {}: the two share what is in them", q.line));
                break;
            }
        }
    }
    let (x, y) = looks(&s, p.turn);
    let off = (degrees(x, y) - g.turn).rem_euclid(360.0);
    if off > TURN_OFF && off < 360.0 - TURN_OFF {
        let four = fitting(&s);
        out.push(format!("a piece stands square to its house: turn it {}, {}, {} or {}", four[0], four[1], four[2], four[3]));
    }
    out
}

// Why a furniture line takes nothing. `list`: the houses round its place, `far` out; `here`: whether one holds it; `floors`: the most
// floors of those that have rooms there.
pub fn why_nothing(w: &World, list: &Vec<HouseSpec>, g: &PieceRemoval, here: bool, floors: i32, far: f64) -> String {
    if !here {
        return String::from("in no house");
    }
    if floors == 0 {
        return String::from("in a house without rooms");
    }
    if g.floor as i32 > floors {
        return format!("no such floor, the house there has {}", floors);
    }
    if g.kind == ALL_FURNITURE {
        return String::from("nothing there");
    }
    let name = FURNITURE[g.kind as usize];
    match nearest(w, list, g) {
        Some((d, x, y)) => format!("nothing there; the nearest {} on floor {} is at {} {}, {} away", name, g.floor, tenth(x), tenth(y), d.round() as i64),
        None => format!("nothing there, and no {} on floor {} within {}", name, g.floor, far),
    }
}

// What one `place` line of the edits `e`, which the world has or is to have, gives (false), or what is wrong with it (true: all its
// warnings in one). The third value: whether it stands in a house at all.
pub fn check_placed(w: &mut World, e: &Edits, g: &PiecePlace) -> (bool, String, bool) {
    let list = houses(w, g.x, g.y, 0.0);
    check_in(w, &mut Copies::new(), &list, e, g)
}

// The same, in the houses of `list` at the line's place and on the copies kept.
pub fn check_in(w: &World, copies: &mut Copies, list: &Vec<HouseSpec>, e: &Edits, g: &PiecePlace) -> (bool, String, bool) {
    let (mut rooms, mut floors) = (false, 0);
    let mut wrong: Vec<String> = Vec::new();
    let mut stands = false;
    for s in list.iter() {
        let slot = match copies.with(w, s, e) {
            Some(v) => v,
            None => continue,
        };
        rooms = true;
        floors = floors.max(s.storeys);
        let p = match slot.placed_piece(g) {
            Some(p) => p,
            None => continue,
        };
        stands = true;
        let said = wrong_in(slot, e, g, p);
        for i in 0..said.len() {
            if !wrong.contains(&said[i]) {
                wrong.push(said[i].clone());
            }
        }
    }
    if list.len() == 0 {
        return (true, String::from("in no house"), false);
    }
    if !rooms {
        return (true, String::from("in a house without rooms"), false);
    }
    if !stands {
        return (true, format!("no such floor, the house there has {}", floors), false);
    }
    if wrong.len() > 0 {
        return (true, wrong.join("; "), true);
    }
    (false, String::from("adds 1"), true)
}

// Where the line from p to q (the house's frame) first meets a piece of a house, as a fraction of it, and the piece's place in its
// list. `without`: places in the list that it goes through.
pub fn piece_along(slot: &PlanSlot, p: [f64; 3], q: [f64; 3], without: &[usize]) -> Option<(f64, usize)> {
    let mut best: Option<(f64, usize)> = None;
    for n in 0..slot.pieces.len() {
        if slot.pieces[n].state == REMOVED || without.contains(&n) {
            continue;
        }
        let t = enter_box(p, q, &piece_block(&slot.spec, &slot.pieces[n]), 0.0);
        let nearer = match best {
            Some(b) => t < b.0,
            None => t <= 1.0,
        };
        if nearer {
            best = Some((t, n));
        }
    }
    best
}

// Where the line from p to q (the house's frame) enters the house's box: 0 from inside, more than 1 if it does not.
pub fn house_along(h: &HouseWalk, p: [f64; 3], q: [f64; 3]) -> f64 {
    let b = Block::new(h.a0 - h.over, h.a1 + h.over, h.f0 - h.over, h.f1 + h.over, h.spec.base, h.top());
    enter_box(p, q, &b, 1.0)
}

// The storey of a house that a height is in.
fn storey_at(s: &HouseSpec, z: f64) -> usize {
    let k = ((z - (s.base + GROUND_UP) + 1.0) / STOREY).floor().max(0.0) as usize;
    k.min(s.storeys as usize - 1)
}

// A point of a house's box as a look met it: the floor or the wall it is on; None: neither, indoors.
pub fn surface(h: &HouseWalk, p: [f64; 3]) -> Option<Met> {
    let (a, f) = to_local(&h.spec, p[0], p[1]);
    let z = p[2];
    let near = 0.1;
    let inside = |b: &Block| a >= b.a0 - near && a <= b.a1 + near && f >= b.f0 - near && f <= b.f1 + near;
    let mut met = Met { house: h.spec, floor: storey_at(&h.spec, z), face: FACE_FLOOR, a: a, f: f, z: z, out: (0.0, 0.0), piece: None };
    for i in 0..h.floors.len() {
        let b = h.floors[i];
        if (z - b.z1).abs() < near && inside(&b) {
            return Some(met);
        }
    }
    let n = h.walls.len();
    for i in 0..(n + h.doors.len()) {
        let b = if i < n {
            h.walls[i].b
        } else {
            match h.door_block(i - n) {
                Some(b) => b,
                None => continue,
            }
        };
        if !inside(&b) || z < b.z0 - near || z > b.z1 + near {
            continue;
        }
        let sides = [((a - b.a0).abs(), -1.0, 0.0), ((a - b.a1).abs(), 1.0, 0.0), ((f - b.f0).abs(), 0.0, -1.0), ((f - b.f1).abs(), 0.0, 1.0)];
        for k in 0..4 {
            let (d, na, nf) = sides[k];
            if d < near {
                // the face that looks indoors: a house's outside is no wall to stand a piece at
                let (x, y) = to_world(&h.spec, a + na * 2.0, f + nf * 2.0);
                if h.indoors(x, y, z) {
                    met.face = FACE_WALL;
                    met.out = (na, nf);
                    return Some(met);
                }
            }
        }
    }
    None
}

// A look that met piece `n` of the house `slot` at `p` (the world's).
pub fn on_piece(slot: &PlanSlot, n: usize, p: [f64; 3]) -> Met {
    let q = slot.pieces[n];
    let b = piece_block(&slot.spec, &q);
    let (a, f) = to_local(&slot.spec, p[0], p[1]);
    let face = if p[2] > b.z1 - 0.1 { FACE_TOP } else { FACE_SIDE };
    Met { house: slot.spec, floor: q.floor, face: face, a: a, f: f, z: p[2], out: (0.0, 0.0), piece: Some((n, q)) }
}

// A piece in the hand: its kind and what was said of it. What was not said goes by where one looks.
#[derive(Clone, Copy)]
pub struct Held {
    pub kind: u8,
    pub floor: Option<u32>,
    pub turn: Option<f64>,
    pub add: i32, // quarter turns on top of that, or of what the look gives: edit mode's wheel
    pub wide: Option<f64>,
    pub deep: Option<f64>,
    pub high: Option<f64>,
    pub up: Option<f64>,
    pub look: Option<u32>,
}

// A quarter `q` of the house turned on by `add` quarters, the way degrees go.
fn turned(s: &HouseSpec, q: u8, add: i32) -> u8 {
    let (x, y) = looks(s, q);
    quarter(s, degrees(x, y) + 90.0 * (add as f64))
}

// The walls of storey k that a piece is not to reach into (the plan's coordinates), as furnish::trouble has it: the outer ones
// always, those between rooms where the planner made them.
fn walls_round(slot: &PlanSlot, k: usize) -> Vec<Rect> {
    let s = &slot.spec;
    let over = slot.over(k);
    let (lo, x1, y1) = (-over, s.w + over, s.d + over);
    let mut out = vec![rect(lo, lo, x1, OUTER_T - over), rect(lo, s.d + over - OUTER_T, x1, y1), rect(lo, lo, OUTER_T - over, y1), rect(s.w + over - OUTER_T, lo, x1, y1)];
    if s.civic == 0 {
        // (floor_geo's first four are the outer walls, without the tower's overhang)
        let geo = floor_geo(&slot.plan, s.w, s.d, k);
        for n in 4..geo.walls.len() {
            out.push(geo.walls[n].r);
        }
    }
    out
}

// A piece (half sizes hx, hy at x, y in the plan's coordinates) that would reach into a wall beside it, or stands within WALL_GAP
// of one, is moved along that wall, or off it, until it clears by WALL_GAP. One that does not fit there is left where it was, for
// the warning to say. `axes`: whether it may move along x and along y. A doorway in a wall is no wall.
fn off_walls(slot: &PlanSlot, k: usize, x: f64, y: f64, hx: f64, hy: f64, axes: [bool; 2]) -> (f64, f64) {
    let s = &slot.spec;
    let walls = walls_round(slot, k);
    let holes = floor_geo(&slot.plan, s.w, s.d, k).holes;
    let (mut px, mut py) = (x, y);
    let mut settled = false;
    for _round in 0..3 {
        settled = true;
        for n in 0..walls.len() {
            let w = walls[n];
            if !rect(px - hx, py - hy, px + hx, py + hy).grown(WALL_GAP).hits(&w) {
                continue;
            }
            let along_x = w.x1 - w.x0 > w.y1 - w.y0;
            let (s0, s1) = if along_x { (w.x0.max(px - hx), w.x1.min(px + hx)) } else { (w.y0.max(py - hy), w.y1.min(py + hy)) };
            let mut door = false;
            for i in 0..holes.len() {
                let h = holes[i];
                let across = if along_x { h.t0 < w.y1 && h.t1 > w.y0 } else { h.t0 < w.x1 && h.t1 > w.x0 };
                door = door || (h.door && h.along_x == along_x && across && h.lo <= s0 + 0.01 && s1 <= h.hi + 0.01);
            }
            if door {
                continue;
            }
            // the shortest way out, to the side the middle of the piece is on
            let mut dx = 0.0;
            let mut dy = 0.0;
            if axes[0] && (px > w.x1 || px < w.x0) {
                dx = if px > w.x1 { w.x1 + WALL_GAP + hx - px } else { w.x0 - WALL_GAP - hx - px };
            }
            if axes[1] && (py > w.y1 || py < w.y0) {
                dy = if py > w.y1 { w.y1 + WALL_GAP + hy - py } else { w.y0 - WALL_GAP - hy - py };
            }
            if dx != 0.0 && (dy == 0.0 || dx.abs() <= dy.abs()) {
                px += dx;
                settled = false;
            } else if dy != 0.0 {
                py += dy;
                settled = false;
            }
        }
        if settled {
            break;
        }
    }
    if settled {
        (px, py)
    } else {
        (x, y)
    }
}

// The `place` line that puts the piece where one looks: on a floor, its front to the eye, to the nearest quarter of the house; at a
// wall, its back to it (a picture or a mirror flat on it, at the height looked at); a table lamp looked at the top of a piece on it.
// A piece that would reach into a wall beside it moves along (off_walls). `slot`: the house met, furnished.
pub fn line_from_look(h: &Held, met: &Met, eye: [f64; 3], slot: &PlanSlot) -> String {
    let s = &met.house;
    let size = furnish::first_size(h.kind);
    let (wide, deep, high) = (h.wide.unwrap_or(size[0]), h.deep.unwrap_or(size[1]), h.high.unwrap_or(size[2]));
    let hung = h.kind == PICTURE || h.kind == MIRROR;
    let (mut a, mut f) = (met.a, met.f);
    let turn = if met.face == FACE_WALL {
        let mut back = 0u8;
        for q in 0..4u8 {
            if front_of(q) == met.out {
                back = q;
            }
        }
        let turn = match h.turn {
            Some(t) => quarter(s, t),
            None => back,
        };
        let turn = turned(s, turn, h.add);
        let (hx, hy) = if turn % 2 == 0 { (wide * 0.5, deep * 0.5) } else { (deep * 0.5, wide * 0.5) };
        let off = if hung { HUNG_GAP } else { WALL_GAP } + if met.out.0 != 0.0 { hx } else { hy };
        a += met.out.0 * off;
        f += met.out.1 * off;
        turn
    } else {
        let (x, y) = to_world(s, a, f);
        turned(s, quarter(s, h.turn.unwrap_or_else(|| degrees(eye[0] - x, eye[1] - y))), h.add)
    };
    let floor = h.floor.unwrap_or(met.floor as u32 + 1);
    let k = floor as usize - 1;
    if met.face != FACE_TOP && k < s.storeys as usize && k < slot.plan.floors.len() {
        let (hx, hy) = if turn % 2 == 0 { (wide * 0.5, deep * 0.5) } else { (deep * 0.5, wide * 0.5) };
        // (the plan's coordinates; at a wall only along it)
        let (x, y) = (a - s.shift + s.w * 0.5, f - s.front_b + s.d);
        let axes = [met.face != FACE_WALL || met.out.0 == 0.0, met.face != FACE_WALL || met.out.1 == 0.0];
        let (px, py) = off_walls(slot, k, x, y, hx, hy, axes);
        a += px - x;
        f += py - y;
    }
    let (x, y) = to_world(s, a, f);
    let (vx, vy) = looks(s, turn);
    let mut line = format!("place {} {} {} floor {} turn {}", FURNITURE[h.kind as usize], tenth(x), tenth(y), floor, degrees(vx, vy));
    if may_rise(h.kind) {
        let above = met.z - (s.base + GROUND_UP + (met.floor as f64) * STOREY);
        // (the top storey's ceiling is lower than the others': the ground floor stands above the house's foot)
        let ceiling = CEILING.min(sites::height(s) - GROUND_UP - (met.floor as f64) * STOREY - 1.0);
        let up = match h.up {
            Some(v) => v,
            None => {
                if hung && met.face == FACE_WALL {
                    (above - high * 0.5).min(ceiling - high).max(0.0)
                } else if h.kind == TABLE_LAMP && met.face == FACE_TOP {
                    above
                } else {
                    0.0
                }
            }
        };
        line.push_str(&format!(" up {}", (up * 10.0).round() / 10.0 + 0.0));
    }
    if let Some(v) = h.wide {
        line.push_str(&format!(" wide {}", v));
    }
    if let Some(v) = h.deep {
        line.push_str(&format!(" deep {}", v));
    }
    if let Some(v) = h.high {
        line.push_str(&format!(" high {}", v));
    }
    if let Some(v) = h.look {
        line.push_str(&format!(" look {}", v));
    }
    line
}

// Would a piece that stops walkers come to stand round a walker (a disc of radius r at (x, y), feet at z) when the world's edits
// become `new`? One that holds him already does not count.
pub fn rises_round(w: &mut World, new: &Edits, x: f64, y: f64, z: f64, r: f64) -> bool {
    let list = houses(w, x, y, NEAR_WALKER);
    for s in list.iter() {
        let mut slot = match furnished(w, s) {
            Some(v) => v,
            None => continue,
        };
        let (a, f) = to_local(s, x, y);
        let held = |slot: &PlanSlot| -> Vec<Block> {
            let mut out = Vec::new();
            for p in slot.pieces.iter() {
                let b = piece_block(s, p);
                if p.blocks && p.state != REMOVED && holds(&b, a, f, z, r) {
                    out.push(b);
                }
            }
            out
        };
        slot.apply(&w.cache.edits, 0);
        let before = held(&slot);
        slot.apply(new, 0);
        let after = held(&slot);
        if after.iter().any(|b| !before.iter().any(|o| o.a0 == b.a0 && o.a1 == b.a1 && o.f0 == b.f0 && o.f1 == b.f1 && o.z0 == b.z0 && o.z1 == b.z1)) {
            return true;
        }
    }
    false
}

// One house, as far as its rooms go: its place, size, storeys, door and the way it faces; not its colours and roof.
fn same_indoors(a: &HouseSpec, b: &HouseSpec) -> bool {
    a.civic == b.civic && a.lcx == b.lcx && a.lcy == b.lcy && a.fx == b.fx && a.fy == b.fy && a.w == b.w && a.d == b.d && a.front_b == b.front_b && a.shift == b.shift && a.storeys == b.storeys && a.door_side == b.door_side
}

// The places (and a removal's radius) of the house lines that only one of the two has.
fn house_spots(a: &Edits, b: &Edits, out: &mut Vec<(f64, f64, f64)>) {
    for p in a.places.iter() {
        if p.kind == edits::HOUSE && !b.places.iter().any(|q| same_line(p, q)) {
            out.push((p.x, p.y, 0.0));
        }
    }
    for p in a.removals.iter() {
        if p.kind == edits::HOUSE && !b.removals.iter().any(|q| q.kind == p.kind && q.x == p.x && q.y == p.y && q.r == p.r) {
            out.push((p.x, p.y, p.r));
        }
    }
}

// How many furniture lines of `new` were for a house as it was: their place is in the footprint of a house that the change of the
// house lines, from the world's to `new`, takes, moves or changes indoors.
pub fn left_behind(w: &mut World, new: &Edits) -> usize {
    if new.pieces_gone.len() == 0 && new.pieces_placed.len() == 0 {
        return 0;
    }
    let mut spots = Vec::new();
    house_spots(&w.cache.edits, new, &mut spots);
    house_spots(new, &w.cache.edits, &mut spots);
    let mut lost: Vec<HouseSpec> = Vec::new();
    for i in 0..spots.len() {
        let (x, y, r) = spots[i];
        let before = houses(w, x, y, r + REACH);
        let mut kept = new.clone();
        std::mem::swap(&mut w.cache.edits, &mut kept);
        let after = houses(w, x, y, r + REACH);
        std::mem::swap(&mut w.cache.edits, &mut kept);
        for s in before.iter() {
            if !after.iter().any(|a| same_indoors(s, a)) {
                lost.push(*s);
            }
        }
    }
    let mut n = 0;
    for g in new.pieces_gone.iter() {
        n += lost.iter().any(|s| footprint_away(s, g.x, g.y) <= 0.0) as usize;
    }
    for g in new.pieces_placed.iter() {
        n += lost.iter().any(|s| footprint_away(s, g.x, g.y) <= 0.0) as usize;
    }
    n
}
