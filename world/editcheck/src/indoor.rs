// The indoor side of the two commands (docs/design/edits.md, "Furniture"): what a furniture line of a file takes, and the listing
// of rooms (`things ... rooms`). Plans and furniture are made here, so that no answer depends on what is loaded.
//
// The world here has the public buildings, as survival does, so that a police station is furnished as one. Every other house is the
// same without them.

use worldgen::edits::{self, chunk_of, Edits, PiecePlace, PieceRemoval, ALL_FURNITURE, FURNITURE};
use worldgen::furnish::{Piece, AT_WINDOW, CEILING, IN_AIR, IN_DOORWAY, IN_PIECE, IN_WALL, NO_WALL, ON_STAIRS, PLACED, REMOVED, TOO_HIGH};
use worldgen::houseplan::{ROOM_BATHROOM, ROOM_BEDROOM, ROOM_HALL, ROOM_KITCHEN, ROOM_LIVING};
use worldgen::organic_rng::js_atan2;
use worldgen::terrain::Ctx;
use worldlib::airfield;
use worldlib::doors::Doors;
use worldlib::housewalk::{self, footprint_away, looks, names_piece, piece_at, to_world, HouseWalk, PlanSlot};
use worldlib::survive_loot::piece_key;
use worldlib::town::{self, house_centre, HouseSpec};
use worldlib::world::World;

use crate::things;

const LOOK_ROUND: f64 = 1000.0; // how far a line that takes nothing is helped to the nearest piece
const REACH: f64 = 600.0; // no house's footprint is farther than this from its middle
const SERVICE: u8 = 10; // worldlib's civic.rs: a room of a public building is of this kind plus the building's code
const TURN_OFF: f64 = 10.0; // degrees a line's turn may be off before the check says so

// A world of the tool's with the public buildings, and with the edits of a file.
pub fn world(idx: usize, organic: bool, relief: bool, e: Option<Edits>) -> World {
    let mut w = things::world_for(idx, organic, relief);
    w.seed.civic = true;
    if let Some(e) = e {
        w.set_edits(e);
    }
    w
}

pub fn said_world() {
    println!("rooms: with the public buildings, as survival has them");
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

// The nearest piece of a kind on a floor to (x, y), in the houses given: how far it is and where.
fn nearest(w: &World, list: &Vec<HouseSpec>, g: &PieceRemoval) -> Option<(f64, f64, f64)> {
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

// What one furniture line of a file takes (false), or why it takes nothing (true: a warning). `w`: world() with the file's edits.
pub fn check(w: &mut World, g: &PieceRemoval) -> (bool, String) {
    let far = g.r.max(LOOK_ROUND);
    let list = houses(w, g.x, g.y, far);
    let mut alone = Edits::none();
    alone.pieces_gone.push(*g);
    let (mut named, mut lamps) = (0, 0);
    // of the houses at the point: is there one, has one rooms, and the most floors of those that have
    let (mut here, mut floors) = (false, 0);
    for s in list.iter() {
        let away = footprint_away(s, g.x, g.y);
        if away > g.r {
            continue;
        }
        here = here || away <= 0.0;
        let mut slot = match furnished(w, s) {
            Some(v) => v,
            None => continue,
        };
        if away <= 0.0 {
            floors = floors.max(s.storeys);
        }
        slot.apply(&alone, 0);
        for p in slot.pieces.iter() {
            if p.floor >= s.storeys as usize || p.state != REMOVED {
                continue;
            }
            if names_piece(s, g, p) {
                named += 1;
            } else {
                lamps += 1; // only a table lamp stands on a piece
            }
        }
    }
    if named > 0 {
        let more = if lamps == 0 {
            String::new()
        } else if lamps > 1 {
            format!(", and the {} lamps on them", lamps)
        } else if named == 1 {
            String::from(", and the lamp on it")
        } else {
            String::from(", and the lamp on one of them")
        };
        return (false, format!("takes {}{}", named, more));
    }
    if !here {
        return (true, String::from("in no house"));
    }
    if floors == 0 {
        return (true, String::from("in a house without rooms"));
    }
    if g.floor as i32 > floors {
        return (true, format!("no such floor, the house there has {}", floors));
    }
    if g.kind == ALL_FURNITURE {
        return (true, String::from("nothing there"));
    }
    let name = FURNITURE[g.kind as usize];
    match nearest(w, &list, g) {
        Some((d, x, y)) => (true, format!("nothing there; the nearest {} on floor {} is at {} {}, {} away", name, g.floor, tenth(x), tenth(y), d.round() as i64)),
        None => (true, format!("nothing there, and no {} on floor {} within {}", name, g.floor, far)),
    }
}

// The line of the file whose piece is at place `n` of a house's furnished and edited list: the placed ones come after the seed's, in
// the order of their lines.
fn line_of(slot: &PlanSlot, e: &Edits, n: usize) -> Option<u32> {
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

// What one `place` line of a file gives (false), or what is wrong with it (true: all its warnings in one). `w`: world() with the
// file's edits, which `e` is.
pub fn check_placed(w: &mut World, e: &Edits, g: &PiecePlace) -> (bool, String) {
    let list = houses(w, g.x, g.y, 0.0);
    let (mut rooms, mut floors) = (false, 0);
    let mut wrong: Vec<String> = Vec::new();
    let mut stands = false;
    for s in list.iter() {
        let mut slot = match furnished(w, s) {
            Some(v) => v,
            None => continue,
        };
        rooms = true;
        floors = floors.max(s.storeys);
        slot.apply(e, 0);
        let p = match slot.placed_piece(g) {
            Some(p) => p,
            None => continue,
        };
        stands = true;
        let said = wrong_in(&slot, e, g, p);
        for i in 0..said.len() {
            if !wrong.contains(&said[i]) {
                wrong.push(said[i].clone());
            }
        }
    }
    if list.len() == 0 {
        return (true, String::from("in no house"));
    }
    if !rooms {
        return (true, String::from("in a house without rooms"));
    }
    if !stands {
        return (true, format!("no such floor, the house there has {}", floors));
    }
    if wrong.len() > 0 {
        return (true, wrong.join("; "));
    }
    (false, String::from("adds 1"))
}

fn room_name(kind: u8) -> &'static str {
    const SERVICES: [&str; 13] = ["lobby", "police", "school", "fire", "power", "nuclear", "prison", "base", "lab", "watch", "service", "tower", "hangar"];
    if kind >= SERVICE {
        let k = (kind - SERVICE) as usize;
        return if k < SERVICES.len() { SERVICES[k] } else { "service" };
    }
    if kind == ROOM_HALL {
        "hall"
    } else if kind == ROOM_LIVING {
        "living"
    } else if kind == ROOM_KITCHEN {
        "kitchen"
    } else if kind == ROOM_BEDROOM {
        "bedroom"
    } else if kind == ROOM_BATHROOM {
        "bathroom"
    } else {
        "room"
    }
}

// A piece as `things ... rooms` lists it.
pub fn thing_line(s: &HouseSpec, p: &Piece) -> String {
    let (x, y) = piece_at(s, p);
    let (vx, vy) = looks(s, p.turn);
    let turn = degrees(vx, vy);
    let (wide, deep) = if p.turn % 2 == 0 { (p.hx * 2.0, p.hy * 2.0) } else { (p.hy * 2.0, p.hx * 2.0) };
    let up = if p.base != 0.0 { format!(" up={}", tenth(p.base)) } else { String::new() };
    format!("thing kind={} floor={} x={} y={} turn={} wide={} deep={} high={} look={}{}", FURNITURE[p.kind as usize], p.floor + 1, tenth(x), tenth(y), tenth(turn), tenth(wide), tenth(deep), tenth(p.height), p.tint, up)
}

// The rooms, doors, windows and furniture of the houses within r of (x, y), the nearest house first, as lines added to `out`.
pub fn list(w: &mut World, x: f64, y: f64, r: f64, out: &mut Vec<String>) {
    let near = houses(w, x, y, r);
    let mut order: Vec<(f64, f64, HouseSpec)> = Vec::new();
    for s in near.iter() {
        let (hx, hy) = house_centre(s);
        let key = (footprint_away(s, x, y), (hx - x) * (hx - x) + (hy - y) * (hy - y));
        let mut at = 0;
        while at < order.len() && (order[at].0 < key.0 || (order[at].0 == key.0 && order[at].1 <= key.1)) {
            at += 1;
        }
        order.insert(at, (key.0, key.1, *s));
    }
    for n in 0..order.len() {
        let s = order[n].2;
        let (hx, hy) = house_centre(&s);
        let head = format!("house x={} y={} turn={} wide={} deep={} floors={} away={}", tenth(hx), tenth(hy), tenth(degrees(s.fx, s.fy)), tenth(s.w), tenth(s.d), s.storeys, order[n].0.round() as i64);
        let slot = match furnished(w, &s) {
            Some(v) => v,
            None => {
                out.push(format!("{} rooms=none", head));
                continue;
            }
        };
        out.push(head);
        let storeys = (s.storeys as usize).min(slot.plan.floors.len());
        let (a0, f0) = (s.shift - s.w * 0.5, s.front_b - s.d);
        let (cell_a, cell_f) = (s.w / (slot.plan.cw as f64), s.d / (slot.plan.ch as f64));
        let (cw, ch) = (slot.plan.cw as f64, slot.plan.ch as f64);
        // a wall between two rooms stands half a cell beyond the boundary of their rectangles; an outer one is the footprint's edge
        let wall = |c: f64, end: f64| if c > 0.01 && c < end - 0.01 { c + 0.5 } else { c };
        for k in 0..storeys {
            for i in 0..slot.plan.floors[k].rooms.len() {
                let room = &slot.plan.floors[k].rooms[i];
                // a room of several rectangles has as many lines, with the same number
                for q in room.rects.iter() {
                    let cells = [[q[0], q[1]], [q[2], q[1]], [q[2], q[3]], [q[0], q[3]]];
                    let mut line = format!("room floor={} kind={} n={}", k + 1, room_name(room.kind), i + 1);
                    for c in 0..4 {
                        let (px, py) = to_world(&s, a0 + wall(cells[c][0], cw) * cell_a, f0 + wall(cells[c][1], ch) * cell_f);
                        line.push_str(&format!(" x{}={} y{}={}", c, tenth(px), c, tenth(py)));
                    }
                    out.push(line);
                }
            }
        }
        let seed = w.seed;
        let ctx = Ctx::new(&seed, &mut w.cache, chunk_of(s.lcx), chunk_of(s.lcy));
        let walk = HouseWalk::new(&ctx, &s, &slot.plan, s.base, true, &Doors::none());
        for c in walk.cuts.iter() {
            let (u, v) = ((c.lo + c.hi) * 0.5, (c.t0 + c.t1) * 0.5);
            let (px, py) = if c.along_i { to_world(&s, u, v) } else { to_world(&s, v, u) };
            out.push(format!("{} floor={} x={} y={} wide={}", if c.door { "door" } else { "window" }, c.floor + 1, tenth(px), tenth(py), tenth(c.hi - c.lo)));
        }
        let mut things: Vec<(f64, usize)> = Vec::new();
        for i in 0..slot.pieces.len() {
            let p = &slot.pieces[i];
            if p.floor >= storeys {
                continue;
            }
            let (px, py) = piece_at(&s, p);
            let d = (px - x) * (px - x) + (py - y) * (py - y);
            let mut at = 0;
            while at < things.len() && things[at].0 <= d {
                at += 1;
            }
            things.insert(at, (d, i));
        }
        for i in 0..things.len() {
            out.push(thing_line(&s, &slot.pieces[things[i].1]));
        }
    }
}
