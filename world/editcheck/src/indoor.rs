// The indoor side of the two commands (docs/design/edits.md, "Furniture"): what a furniture line of a file takes, and the listing
// of rooms (`things ... rooms`). Plans and furniture are made here, so that no answer depends on what is loaded.
//
// The world here has the public buildings, as survival does, so that a police station is furnished as one. Every other house is the
// same without them.

use worldgen::edits::{chunk_of, Edits, PiecePlace, PieceRemoval, ALL_FURNITURE, FURNITURE};
use worldgen::furnish::{Piece, REMOVED};
use worldgen::houseplan::{ROOM_BATHROOM, ROOM_BEDROOM, ROOM_HALL, ROOM_KITCHEN, ROOM_LIVING};
use worldgen::terrain::Ctx;
use worldlib::doors::Doors;
use worldlib::housewalk::{footprint_away, looks, names_piece, piece_at, to_world, HouseWalk};
use worldlib::indoors::{self, and_lamps, nearest};
pub use worldlib::indoors::{degrees, furnished, houses, tenth};
use worldlib::town::{house_centre, HouseSpec};
use worldlib::world::World;

use crate::things;

const LOOK_ROUND: f64 = 1000.0; // how far a line that takes nothing is helped to the nearest piece
const SERVICE: u8 = 10; // worldlib's civic.rs: a room of a public building is of this kind plus the building's code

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
        return (false, format!("takes {}{}", named, and_lamps(named, lamps)));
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

// What one `place` line of a file gives (false), or what is wrong with it (true). `w`: world() with the file's edits, which `e` is.
pub fn check_placed(w: &mut World, e: &Edits, g: &PiecePlace) -> (bool, String) {
    let (wrong, said, _) = indoors::check_placed(w, e, g);
    (wrong, said)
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
