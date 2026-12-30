//! What a client says to the server.

// Made from world/wire/src/ask.rt by tools/strip.sh: change that file, not this one.

use crate::bytes::{put_text, put_u16, put_u32, put_u64, Rest};

/// The length of a player's secret, in bytes.
pub const KEY: u8 = 16;
/// The longest name a player may have, in bytes.
pub const NAME_MOST: u8 = 24;
/// The longest invite word, in bytes.
pub const WORD_MOST: u8 = 32;
/// What one wears: a byte for each of Outfit's fields in worldlib's people.rs, in their order. Room for more of them.
pub const LOOKS_MOST: u8 = 16;
/// The keeper's secret, and the longest line it may say with it, in bytes.
pub const SECRET_MOST: u8 = 64;
pub const LINE_MOST: u8 = 250;

pub enum Ask {
    /// The first message. `key` is the player's secret of KEY bytes, or empty for a new player.
    Hello { protocol: u16, world: u32, key: Vec<u8>, name: Vec<u8>, word: Vec<u8>, looks: Vec<u8> },
    /// One step's input. `ahead` and `aside` are 128 for nothing, 255 for all of it; `yaw` is 65536ths of a turn. `turn`: the one, of Tell's
    /// Seated, that it was pressed in (0 before the first).
    Step { seq: u32, ahead: u8, aside: u8, held: u16, yaw: u16, pitch: u16, turn: u8 },
    /// One has changed one's clothes.
    Looks { looks: Vec<u8> },
    /// Who is there, and may I come in? Asked before any Hello, by a list of servers. This message and its answer stay as they are in every
    /// version, so that a game can tell that a server is of another one.
    Who,
    /// The server's keeper says something: a line of words, with the secret in every one.
    Keep { secret: Vec<u8>, line: Vec<u8> },
    /// Opens (1) or shuts (0) a door. It is named by its house's lot, the bits of two f64, and its number in the house.
    Door { lot_x: u64, lot_y: u64, n: u16, opens: u8 },
    /// What is in this house?
    House { lot_x: u64, lot_y: u64 },
    /// Takes a thing (`want` 1), or opens (1) or shuts (0) a front, by its number in the house.
    Take { lot_x: u64, lot_y: u64, id: u64, want: u8 },
    /// Drags `count` of what is in a cell to another cell, `turned` (1) or not (0). Places are gamerules' ones (the hands 0, the body 1 to 7,
    /// 16 and up the grid of the garment at that place) and 24, the cells of the garment `id` that lies on the ground.
    Move { id: u32, from_place: u8, from_x: u8, from_y: u8, to_place: u8, to_x: u8, to_y: u8, turned: u8, count: u16 },
    /// Puts what is in a cell of one's own down on the ground, with all that is in it.
    Drop { place: u8, x: u8, y: u8 },
    /// Picks up a thing that lies on the ground: into that cell, or anywhere (place 255) as much of it as there is room for.
    Pick { id: u32, place: u8, x: u8, y: u8, turned: u8 },
    /// Looks into the garment `id` that lies on the ground, as well as into those already looked into (8 at most), or (0) into none any more.
    Open { id: u32 },
    /// Gets into a vehicle, at `place` of it (255: the first that is free). `id` is its record's number; or 0: the seed's one of that kind, chunk
    /// (each number plus 32768) and place among the chunk's. With another `id` those four do not count.
    Board { kind: u8, area_x: u16, area_y: u16, n: u16, id: u32, place: u8 },
    /// Gets out of it, or jumps.
    Leave,
    /// Field-dresses an animal carcass by its id.
    Dress { id: u32 },
}

pub fn write(ask: &Ask) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    match ask {
        Ask::Hello { protocol, world, key, name, word, looks } => {
            out.push(1);
            put_u16(&mut out, *protocol);
            put_u32(&mut out, *world);
            put_text(&mut out, key);
            put_text(&mut out, name);
            put_text(&mut out, word);
            put_text(&mut out, looks);
        }
        Ask::Step { seq, ahead, aside, held, yaw, pitch, turn } => {
            out.push(2);
            put_u32(&mut out, *seq);
            out.push(*ahead);
            out.push(*aside);
            put_u16(&mut out, *held);
            put_u16(&mut out, *yaw);
            put_u16(&mut out, *pitch);
            out.push(*turn);
        }
        Ask::Looks { looks } => {
            out.push(3);
            put_text(&mut out, looks);
        }
        Ask::Who => out.push(4),
        Ask::Keep { secret, line } => {
            out.push(5);
            put_text(&mut out, secret);
            put_text(&mut out, line);
        }
        Ask::Door { lot_x, lot_y, n, opens } => {
            out.push(6);
            put_u64(&mut out, *lot_x);
            put_u64(&mut out, *lot_y);
            put_u16(&mut out, *n);
            out.push(*opens);
        }
        Ask::House { lot_x, lot_y } => {
            out.push(7);
            put_u64(&mut out, *lot_x);
            put_u64(&mut out, *lot_y);
        }
        Ask::Take { lot_x, lot_y, id, want } => {
            out.push(8);
            put_u64(&mut out, *lot_x);
            put_u64(&mut out, *lot_y);
            put_u64(&mut out, *id);
            out.push(*want);
        }
        Ask::Move { id, from_place, from_x, from_y, to_place, to_x, to_y, turned, count } => {
            out.push(9);
            put_u32(&mut out, *id);
            out.push(*from_place);
            out.push(*from_x);
            out.push(*from_y);
            out.push(*to_place);
            out.push(*to_x);
            out.push(*to_y);
            out.push(*turned);
            put_u16(&mut out, *count);
        }
        Ask::Drop { place, x, y } => {
            out.push(10);
            out.push(*place);
            out.push(*x);
            out.push(*y);
        }
        Ask::Pick { id, place, x, y, turned } => {
            out.push(11);
            put_u32(&mut out, *id);
            out.push(*place);
            out.push(*x);
            out.push(*y);
            out.push(*turned);
        }
        Ask::Open { id } => {
            out.push(12);
            put_u32(&mut out, *id);
        }
        Ask::Board { kind, area_x, area_y, n, id, place } => {
            out.push(13);
            out.push(*kind);
            put_u16(&mut out, *area_x);
            put_u16(&mut out, *area_y);
            put_u16(&mut out, *n);
            put_u32(&mut out, *id);
            out.push(*place);
        }
        Ask::Leave => out.push(14),
        Ask::Dress { id } => {
            out.push(15);
            put_u32(&mut out, *id);
        }
    }
    out
}

fn hello(mut r: Rest) -> Option<Ask> {
    let protocol = r.u16()?;
    let world = r.u32()?;
    let key = r.text(KEY)?;
    let name = r.text(NAME_MOST)?;
    let word = r.text(WORD_MOST)?;
    let looks = r.last_text(LOOKS_MOST)?;
    Some(Ask::Hello { protocol, world, key, name, word, looks })
}

fn step(mut r: Rest) -> Option<Ask> {
    let seq = r.u32()?;
    let ahead = r.u8()?;
    let aside = r.u8()?;
    let held = r.u16()?;
    let yaw = r.u16()?;
    let pitch = r.u16()?;
    let turn = r.last_u8()?;
    Some(Ask::Step { seq, ahead, aside, held, yaw, pitch, turn })
}

fn board(mut r: Rest) -> Option<Ask> {
    let kind = r.u8()?;
    let area_x = r.u16()?;
    let area_y = r.u16()?;
    let n = r.u16()?;
    let id = r.u32()?;
    let place = r.last_u8()?;
    Some(Ask::Board { kind, area_x, area_y, n, id, place })
}

fn keep(mut r: Rest) -> Option<Ask> {
    let secret = r.text(SECRET_MOST)?;
    let line = r.last_text(LINE_MOST)?;
    Some(Ask::Keep { secret, line })
}

fn door(mut r: Rest) -> Option<Ask> {
    let lot_x = r.u64()?;
    let lot_y = r.u64()?;
    let n = r.u16()?;
    let opens = r.last_u8()?;
    Some(Ask::Door { lot_x, lot_y, n, opens })
}

fn house(mut r: Rest) -> Option<Ask> {
    let lot_x = r.u64()?;
    let lot_y = r.u64()?;
    if !r.done() {
        return None;
    }
    Some(Ask::House { lot_x, lot_y })
}

fn take(mut r: Rest) -> Option<Ask> {
    let lot_x = r.u64()?;
    let lot_y = r.u64()?;
    let id = r.u64()?;
    let want = r.last_u8()?;
    Some(Ask::Take { lot_x, lot_y, id, want })
}

fn shift(mut r: Rest) -> Option<Ask> {
    let id = r.u32()?;
    let from_place = r.u8()?;
    let from_x = r.u8()?;
    let from_y = r.u8()?;
    let to_place = r.u8()?;
    let to_x = r.u8()?;
    let to_y = r.u8()?;
    let turned = r.u8()?;
    let count = r.last_u16()?;
    Some(Ask::Move { id, from_place, from_x, from_y, to_place, to_x, to_y, turned, count })
}

fn let_go(mut r: Rest) -> Option<Ask> {
    let place = r.u8()?;
    let x = r.u8()?;
    let y = r.last_u8()?;
    Some(Ask::Drop { place, x, y })
}

fn pick(mut r: Rest) -> Option<Ask> {
    let id = r.u32()?;
    let place = r.u8()?;
    let x = r.u8()?;
    let y = r.u8()?;
    let turned = r.last_u8()?;
    Some(Ask::Pick { id, place, x, y, turned })
}

/// The message these bytes are, if they are one, to the last byte.
pub fn read(bytes: &[u8]) -> Option<Ask> {
    let mut r = Rest::of(bytes);
    match r.u8()? {
        1 => return hello(r),
        2 => return step(r),
        3 => return Some(Ask::Looks { looks: r.last_text(LOOKS_MOST)? }),
        4 => return if r.done() { Some(Ask::Who) } else { None },
        5 => return keep(r),
        6 => return door(r),
        7 => return house(r),
        8 => return take(r),
        9 => return shift(r),
        10 => return let_go(r),
        11 => return pick(r),
        12 => return Some(Ask::Open { id: r.last_u32()? }),
        13 => return board(r),
        14 => return if r.done() { Some(Ask::Leave) } else { None },
        15 => return Some(Ask::Dress { id: r.last_u32()? }),
        _ => return None,
    }
}

/// The promise of this file in one line: what is written is what is read.
pub fn there_and_back(ask: &Ask) -> Option<Ask> {
    read(&write(ask))
}
