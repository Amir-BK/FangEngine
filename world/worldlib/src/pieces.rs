// pieces - how a piece of furniture is told from the others of its house: by numbers made of its place, the same for whoever asks.

use worldgen::furnish::{Piece, PLACED};

pub(crate) fn mix(a: u32, b: u32) -> u32 {
    let mut h = a ^ b.wrapping_mul(0x9E3779B1);
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EBCA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2AE35);
    h ^ (h >> 16)
}

pub(crate) fn place_hash(p: &Piece) -> u32 {
    let tenth = |v: f64| (v * 10.0).round() as i64 as u32;
    mix(mix(mix(p.floor as u32 + 1, p.kind as u32 + 1), tenth(p.x)), tenth(p.y))
}

// The number a piece's contents are kept under (Key::n): its place in the house's list for one of the seed's; for one a file placed,
// whose place in the list goes by the other lines, its storey, kind and place, with the top bit set.
pub fn piece_key(n: usize, p: &Piece) -> u32 {
    if p.state == PLACED {
        0x8000_0000 | place_hash(p)
    } else {
        n as u32
    }
}

// Changes when the furniture of a house does.
pub(crate) fn furniture_stamp(pieces: &Vec<Piece>) -> u32 {
    let mut h = pieces.len() as u32;
    for p in pieces.iter() {
        h = mix(h, mix(place_hash(p), p.state as u32));
    }
    h
}
