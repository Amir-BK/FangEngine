//! What a client says to the server.

// Made from world/wire/src/ask.rt by tools/strip.sh: change that file, not this one.

use crate::bytes::{put_text, put_u16, put_u32, Rest};

/// The length of a player's secret, in bytes.
pub const KEY: u8 = 16;
/// The longest name a player may have, in bytes.
pub const NAME_MOST: u8 = 24;
/// The longest invite word, in bytes.
pub const WORD_MOST: u8 = 32;

pub enum Ask {
    /// The first message. `key` is the player's secret of KEY bytes, or empty for a new player.
    Hello { protocol: u16, world: u32, key: Vec<u8>, name: Vec<u8>, word: Vec<u8> },
    /// One step's input. `ahead` and `aside` are 128 for nothing, 255 for all of it; `yaw` is 65536ths of a turn.
    Step { seq: u32, ahead: u8, aside: u8, held: u16, yaw: u16, pitch: u16 },
}

pub fn write(ask: &Ask) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    match ask {
        Ask::Hello { protocol, world, key, name, word } => {
            out.push(1);
            put_u16(&mut out, *protocol);
            put_u32(&mut out, *world);
            put_text(&mut out, key);
            put_text(&mut out, name);
            put_text(&mut out, word);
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
    }
    out
}

fn hello(mut r: Rest) -> Option<Ask> {
    let protocol = r.u16()?;
    let world = r.u32()?;
    let key = r.text(KEY)?;
    let name = r.text(NAME_MOST)?;
    let word = r.last_text(WORD_MOST)?;
    Some(Ask::Hello { protocol, world, key, name, word })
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

/// The message these bytes are, if they are one, to the last byte.
pub fn read(bytes: &[u8]) -> Option<Ask> {
    let mut r = Rest::of(bytes);
    match r.u8()? {
        1 => return hello(r),
        2 => return step(r),
        _ => return None,
    }
}

/// The promise of this file in one line: what is written is what is read.
pub fn there_and_back(ask: &Ask) -> Option<Ask> {
    read(&write(ask))
}
