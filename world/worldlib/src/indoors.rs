// indoors - what a furniture line means in the world's houses (docs/design/edits.md, "Furniture"), for whoever asks: the check of an
// edit file (editcheck) and the console. Plans and furniture are made here, so that no answer depends on what is loaded.

use worldgen::edits::{self, chunk_of, Edits, PiecePlace, PieceRemoval, FURNITURE};
use worldgen::furnish::{Piece, AT_WINDOW, CEILING, IN_AIR, IN_DOORWAY, IN_PIECE, IN_WALL, NO_WALL, ON_STAIRS, PLACED, TOO_HIGH};
use worldgen::organic_rng::js_atan2;
use worldgen::terrain::Ctx;

use crate::airfield;
use crate::housewalk::{self, footprint_away, looks, piece_at, PlanSlot};
use crate::survive_loot::piece_key;
use crate::town::{self, HouseSpec};
use crate::world::World;

const REACH: f64 = 600.0; // no house's footprint is farther than this from its middle
const TURN_OFF: f64 = 10.0; // degrees a line's turn may be off before it is said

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

// What one `place` line of the edits `e`, which the world has, gives (false), or what is wrong with it (true: all its warnings in
// one). The third value: whether it stands in a house at all.
pub fn check_placed(w: &mut World, e: &Edits, g: &PiecePlace) -> (bool, String, bool) {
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
