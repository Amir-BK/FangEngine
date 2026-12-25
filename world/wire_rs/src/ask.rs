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
    /// One step's input. `ahead` and `aside` are 128 for nothing, 255 for all of it; `yaw` is 65536ths of a turn.
    Step { seq: u32, ahead: u8, aside: u8, held: u16, yaw: u16, pitch: u16 },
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
    /// Moves a stack from a pocket to another.
    Move { from: u8, to: u8 },
    /// Puts all of a pocket down on the ground.
    Drop { from: u8 },
    /// Picks up a thing that lies on the ground, as much of it as there is room for.
    Pick { id: u32 },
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
        Ask::Step { seq, ahead, aside, held, yaw, pitch } => {
            out.push(2);
            put_u32(&mut out, *seq);
            out.push(*ahead);
            out.push(*aside);
            put_u16(&mut out, *held);
            put_u16(&mut out, *yaw);
            put_u16(&mut out, *pitch);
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
        Ask::Move { from, to } => {
            out.push(9);
            out.push(*from);
            out.push(*to);
        }
        Ask::Drop { from } => {
            out.push(10);
            out.push(*from);
        }
        Ask::Pick { id } => {
            out.push(11);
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
    let pitch = r.last_u16()?;
    Some(Ask::Step { seq, ahead, aside, held, yaw, pitch })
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
    let from = r.u8()?;
    let to = r.last_u8()?;
    Some(Ask::Move { from, to })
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
        10 => return Some(Ask::Drop { from: r.last_u8()? }),
        11 => return Some(Ask::Pick { id: r.last_u32()? }),
        _ => return None,
    }
}

/// The promise of this file in one line: what is written is what is read.
pub fn there_and_back(ask: &Ask) -> Option<Ask> {
    read(&write(ask))
}
